//! Fan curve: temperature (C) -> target speed (rpm). Same rules as `egri_dogrula` in Python 1.1.

use serde::de::{self, Deserializer};
use serde::ser::{SerializeTuple, Serializer};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Curve point. A `[c, rpm]` array in JSON.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Point {
    pub c: f32,
    pub rpm: u16,
}

impl Serialize for Point {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut t = s.serialize_tuple(2)?;
        t.serialize_element(&self.c)?;
        t.serialize_element(&self.rpm)?;
        t.end()
    }
}

impl<'de> Deserialize<'de> for Point {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let (c, r): (f64, f64) = Deserialize::deserialize(d)?;
        if !r.is_finite() || !(0.0..=u16::MAX as f64).contains(&r.round()) {
            return Err(de::Error::custom(CurveError::Range));
        }
        Ok(Point { c: c as f32, rpm: r.round() as u16 })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CurveError {
    #[error("A curve must have 2-10 points")]
    Number,
    #[error("A curve point is outside the allowed range")]
    Range,
    #[error("Two points can't have the same temperature")]
    Pair,
    #[error("A curve point must be [temperature, rpm]")]
    Format,
}

/// Validated curve: 2-10 points, sorted by temperature, no duplicate temperature.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Vec<Point>", into = "Vec<Point>")]
pub struct Curve(Vec<Point>);

impl TryFrom<Vec<Point>> for Curve {
    type Error = CurveError;
    fn try_from(n: Vec<Point>) -> Result<Self, CurveError> {
        Curve::new(n)
    }
}

impl From<Curve> for Vec<Point> {
    fn from(e: Curve) -> Vec<Point> {
        e.0
    }
}

impl Curve {
    pub fn new(mut n: Vec<Point>) -> Result<Curve, CurveError> {
        if !(2..=10).contains(&n.len()) {
            return Err(CurveError::Number);
        }
        for p in &mut n {
            if !p.c.is_finite() || !(0.0..=110.0).contains(&p.c) || p.rpm > 3000 {
                return Err(CurveError::Range);
            }
            p.c = (p.c * 10.0).round() / 10.0; // round to 0.1 C like 1.1
        }
        n.sort_by(|a, b| a.c.total_cmp(&b.c));
        if n.windows(2).any(|w| w[0].c == w[1].c) {
            return Err(CurveError::Pair);
        }
        Ok(Curve(n))
    }

    pub fn points(&self) -> &[Point] {
        &self.0
    }

    /// First speed before the first point, last speed after the last one, linear in between.
    pub fn rpm(&self, c: f32) -> f32 {
        let n = &self.0;
        if c <= n[0].c {
            return n[0].rpm as f32;
        }
        for w in n.windows(2) {
            if c <= w[1].c {
                let (a, b) = (w[0], w[1]);
                return a.rpm as f32 + (b.rpm as f32 - a.rpm as f32) * (c - a.c) / (b.c - a.c);
            }
        }
        n[n.len() - 1].rpm as f32
    }

    /// Reads a raw JSON value (`[[c, rpm], ...]`) with a readable error.
    pub fn from_json_value(v: &Value) -> Result<Curve, CurveError> {
        let array = v.as_array().ok_or(CurveError::Number)?;
        if !(2..=10).contains(&array.len()) {
            return Err(CurveError::Number);
        }
        let mut points = Vec::with_capacity(array.len());
        for p in array {
            let pair = p.as_array().filter(|a| a.len() == 2).ok_or(CurveError::Format)?;
            let c = pair[0].as_f64().ok_or(CurveError::Format)?;
            let r = pair[1].as_f64().ok_or(CurveError::Format)?;
            if !(0.0..=3000.0).contains(&r.round()) {
                return Err(CurveError::Range);
            }
            points.push(Point { c: c as f32, rpm: r.round() as u16 });
        }
        Curve::new(points)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(c: f32, rpm: u16) -> Point {
        Point { c, rpm }
    }
    fn balanced_case() -> Curve {
        Curve::new(vec![n(40.0, 600), n(43.0, 800), n(46.0, 1100), n(49.0, 1450), n(52.0, 1800)]).unwrap()
    }

    #[test]
    fn balanced_case_curve() {
        let e = balanced_case();
        assert_eq!(e.rpm(30.0), 600.0);
        assert!((e.rpm(41.5) - 700.0).abs() < 0.01);
        assert_eq!(e.rpm(60.0), 1800.0);
    }

    #[test]
    fn curve_rules() {
        let error = |v: Vec<Point>| Curve::new(v).unwrap_err().to_string();
        assert_eq!(error(vec![n(40.0, 600)]), "A curve must have 2-10 points");
        let eleven: Vec<Point> = (0..11).map(|i| n(30.0 + i as f32, 600)).collect();
        assert_eq!(error(eleven), "A curve must have 2-10 points");
        assert_eq!(error(vec![n(40.0, 600), n(50.0, 5000)]), "A curve point is outside the allowed range");
        assert_eq!(error(vec![n(40.0, 600), n(120.0, 900)]), "A curve point is outside the allowed range");
        assert_eq!(error(vec![n(40.0, 600), n(40.0, 900)]), "Two points can't have the same temperature");
        // points given out of order are sorted
        let e = Curve::new(vec![n(50.0, 900), n(40.0, 600)]).unwrap();
        assert_eq!(e.points()[0].c, 40.0);
    }

    #[test]
    fn point_is_json_array() {
        let e = balanced_case();
        let s = serde_json::to_string(&e).unwrap();
        assert_eq!(s, "[[40.0,600],[43.0,800],[46.0,1100],[49.0,1450],[52.0,1800]]");
        let g: Curve = serde_json::from_str("[[40,600],[40.5,700]]").unwrap();
        assert_eq!(g.points()[1], n(40.5, 700));
        assert!(serde_json::from_str::<Curve>("[[40,600],[41,70000]]").is_err());
        assert!(serde_json::from_str::<Curve>("[[40,600],[41,5000]]").is_err());
        assert!(serde_json::from_str::<Curve>("[[40,600]]").is_err());
    }
}
