//! Gercek hidapi tasimasi: MI_00 komut (feature report), MI_01 olay (interrupt).

use crate::cerceve::RAPOR_BOYUT;
use crate::cihaz::{CihazHata, HidTasima};
use hidapi::{HidApi, HidDevice};

const VID: u16 = 0x1532;
const PID: u16 = 0x0F51;

struct GercekKutu {
    komut: HidDevice,
    olay: Option<HidDevice>,
}

fn io_hata(e: hidapi::HidError) -> std::io::Error {
    std::io::Error::other(e.to_string())
}

impl HidTasima for GercekKutu {
    fn ozellik_gonder(&mut self, r: &[u8; RAPOR_BOYUT]) -> std::io::Result<()> {
        self.komut.send_feature_report(r).map_err(io_hata)
    }

    fn ozellik_al(&mut self) -> std::io::Result<Vec<u8>> {
        let mut tampon = [0u8; RAPOR_BOYUT];
        tampon[0] = 0;
        let n = self.komut.get_feature_report(&mut tampon).map_err(io_hata)?;
        Ok(tampon[..n.min(RAPOR_BOYUT)].to_vec())
    }

    fn olay_oku(&mut self, ms: i32) -> std::io::Result<Option<Vec<u8>>> {
        let Some(olay) = self.olay.as_ref() else {
            // Olay arayuzu yok: bekleme suresi kadar uyu, olay yok say.
            std::thread::sleep(std::time::Duration::from_millis(ms.max(0) as u64));
            return Ok(None);
        };
        let mut tampon = [0u8; 64];
        let n = olay.read_timeout(&mut tampon, ms).map_err(io_hata)?;
        if n == 0 { Ok(None) } else { Ok(Some(tampon[..n].to_vec())) }
    }
}

/// Kutu saniyeler arayla yeniden acilabilir: olay arayuzu uyarisi surec boyunca bir kez yazilir.
fn bir_kez_uyar(mesaj: &str) {
    static UYARILDI: std::sync::Once = std::sync::Once::new();
    UYARILDI.call_once(|| log::warn!("{mesaj}"));
}

/// Core X V2'yi acar. Komut arayuzu (0) zorunlu; olay arayuzu (1) acilamazsa
/// uyari yazilir ve olaysiz devam edilir.
pub fn kutuyu_ac() -> Result<Box<dyn HidTasima>, CihazHata> {
    let api = HidApi::new().map_err(io_hata)?;
    let mut komut_yol = None;
    let mut olay_yol = None;
    for d in api.device_list().filter(|d| d.vendor_id() == VID && d.product_id() == PID) {
        match d.interface_number() {
            0 => komut_yol = komut_yol.or_else(|| Some(d.path().to_owned())),
            1 => olay_yol = olay_yol.or_else(|| Some(d.path().to_owned())),
            _ => {}
        }
    }
    let komut_yol = komut_yol.ok_or(CihazHata::Bulunamadi)?;
    let komut = api.open_path(&komut_yol).map_err(io_hata)?;
    let olay = match olay_yol {
        Some(y) => match api.open_path(&y) {
            Ok(d) => Some(d),
            Err(e) => {
                bir_kez_uyar(&format!("olay arayuzu acilamadi: {e}"));
                None
            }
        },
        None => {
            bir_kez_uyar("olay arayuzu bulunamadi");
            None
        }
    };
    Ok(Box::new(GercekKutu { komut, olay }))
}
