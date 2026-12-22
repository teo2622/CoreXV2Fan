@echo off & chcp 65001 >nul & where py >nul 2>nul && (py -3 -x "%~f0" %*) || (echo Python bulunamadi. https://www.python.org/downloads/ adresinden Python'u kurup tekrar dene. & pause) & exit /b
# -*- coding: utf-8 -*-
# Core X V2 Fan - kurulum
# Bu dosya hem Windows komut dosyasi (.bat) hem de Python betigidir: ilk satir Python'u
# "-x" ile (ilk satiri atlayarak) bu dosyanin kendisi uzerinde calistirir.
# Uygulamanin kaynak kodu asagida sikistirilmis olarak gomuludur (KAYNAK).

import base64
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.parse
import urllib.request
import zlib

UYGULAMA = "CoreXV2Fan"
GORUNEN_AD = "Core X V2 Fan"
VERSIYON = "1.1"
PAKETLER = ["pyinstaller>=6.11", "hidapi", "pystray", "pillow"]
KURULUM_DIZIN = os.path.join(os.environ.get("LOCALAPPDATA", ""), "Programs", UYGULAMA)
EXE = os.path.join(KURULUM_DIZIN, UYGULAMA + ".exe")
AYAR_DIZIN = os.path.join(os.environ.get("APPDATA", ""), UYGULAMA)
OTURUM_DOSYA = os.path.join(AYAR_DIZIN, "oturum.json")
KALDIR_ANAHTAR = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\CoreXV2Fan"
PENCERESIZ = 0x08000000  # CREATE_NO_WINDOW

KAYNAK = (
    "c-qx{%X=G1lHVPFMX7pvRn-lE07yy{D6&n7Y>5{2Fe!DnhE1c3K!L2mbAbXykjwq{WZ&)Yvv2O3=Q@2^U*@#Z{3H99_!p6n%B%+n"
    "YBcNh?6!!i%8bm6jEszoSGulSdODhf&QHz{4d?q{=v17;;3}Lr$=j$M4V^AN^+v;ZGU_|C`Pr-=41#G?D!mA%fisQTL9ZX3MNTuR"
    "cYla#y>QrxrqQqy4jnI;1oPRIQ!hJiZQWUW=sbS9?K<P27sioadiLg>0SJ%|qSHzEJeYJo1e5UPXc)z#iSr>mb*8i7tUbfO9dyb&"
    "kK=K3Wu-rA2mSNWG;VIxHr7`<K^#>7FdYs35{=6EpV37}_NZ1y%fqPa)Glkg80KIW)6Y79hn=wN9KLz!W2m#qtUnt#-f1+!z^?pe"
    "iQtXrPG#VXqp=eWr*Y8lJLgd+7)SUpjR7B@`u)*|Qt4^XkEU@n83dvtb>pWW8t7g%ybPVx|0>%~9FC_EdNw!<@%LM291h#zB+RQ^"
    "sffZ!<!R6f+o6Qv{fH?TeV95yJL>a%1kUMb-VdGAVA>BRem=}z(C=WZ8m5}~dE|&s(L|x3jk=eui$)8CQYDmBKrK@c3s>}d!F(9>"
    "fZ7h`%y&9K<zVK7y-6?(oOy5+Ov>o$G-hHemEMSvmYtVTdor4iy0Np@IScQDqEsK8!KgzNAcizahFGuP?}W~IaD|s=AwK!l(#|}X"
    "V3<wk>zy}mc6Z+HeEsv!$!LH6IS}8OU`nOeul8OZ>^J2?I6}|I(-0#bV*;H~e}F$_XFlqI@@ZL6Wl)b3qI9+7Vnvmr!FV)@L0)I$"
    "U@{HWb9*$NtKZy|{M{d&okhd5)MNEL7<T&MWUAhe^sk8qISt#BFxDTYv(xcp)DEY~o4NiOpHIS|V>A>;0}W_4>Gz}4>LmR88RkK~"
    "#d15H0IT7o)SZk57(u@uw&MtM>&PM<sv*A8Qmmrv1<)qHJ_)Ab^S5u`916J4#gNL*Th$l(c*Io%4A~FHn*zcQt-qg^>8rqK>4&|;"
    "qy6`<UpZTjTd&sL(hvK)_+7iKudg;rZ{$Pm`}Mlxe3j;DrP90i&)yyEyxgJc2_?9to%cJ3t=;|K?-StB6#a<LtA7|pLk|z(@FJRw"
    "hSjq$_FPFxZdn%#FUJ_(3<&Vte{_An?5I|J3HSBU`<*o0q($&WlMr3MbnyDw5|z$o!~U#SjW1(VdHwd?;k%bh)EdRK2vtjayU+Go"
    "Zw_C7zkjf>mgGUG@dE7}P)o}o>)`d%or7gC=DwMX&L+WN>YCVlv2(Dyf7sf2we$S#&LJ9`xJO_Lv@!gwS;Wth1N{7SHkpLO_y;T<"
    "5bDqGhLSP=Y)<s<>sK$|9RU>j7sT<z!$Lvxpuwwfh{nGU`qL0x|NY+K!QRpS3zWQOX6GJZbwyWhQ$F*%9=5?&cs2oV#fRhLwMN-l"
    "uhmY<&hgrM*?A~`Zj_yRP5fTRHdtSizgO{l1HVto3COeY%!K#=o7CDm7k`MK59Ch+;>LOc@lnHucq9I}yWx;{;w_yg__D|7*@pc2"
    "03hq~_akabbYZ=5d*|2DwRKVa0ii>7zL7xOK$~@mv5k%V&c6vK-4V9W;dF8TS2vPQ*Ax7#t>O2o{QVHW<rvp%OAMf<Cy^#Xfqbx$"
    "fPA=~fZWKU{{}2;=kRFf{r<tutAv=u#)vlDL2&8Hfd;)e>bAhhyHTG$sacbs#Rsrae4{O;+6luk{qPjA`m!XAVj5x}p0vPh3DomZ"
    ">>Q0pv4Yh<AK=p@<Z-&U$Wp4(AR4wN;{j@b+|;|^Qof^s%a`-ug5--q&^im-QEz}|TGJuQG*k)ju6BsA3_|%q)r8>HQvhokAb>>E"
    "?CTkA!Qh)j7cK+>Lg?Gc3<88Cjw!#QSrjuXo*%8#iVub@$RnLuQs*={>j%R)l5fQ9z1VsGYUf33XZK*|aGxfSAQ93axVo|-dL)UM"
    "o@qYu_~}nQB>>Mq{<${|dk`VOfNrn_0Z?n_aOYtE*?#MYhytWkDq;J_PbCC^JssdDIAp>OOQo+MV12RwIda!2l}Okns&93`gdt{m"
    "^dRM2h{r<^4-E#~6tl)3%MJ;(z5~&mzBZi4=z2I573rZ~YwA@s2_kIjKLq_*xHp-M!1SL$NDDvxI*FV{rCtMwUL25AKkCo^@+$<b"
    "PrtcBHsvqqBQSG(!f(3NBxG*xaMDJ$o5Ql>Q70i`&c^-F=gv|eA&B1FavDk9{66k+|F{FwPro_G_=ip@pML9=9Z=$l5D9fp>3?X8"
    "dfM%eg4i1#*G{mrMZ?&ej3Bal>UI6Z_x*IoYlO6zF$aW5wDQXd{R0ZA-Lb>b6_5n^D#DoQ#DlJW`t{RqL#OlUx4+PjPGEFhA-Woj"
    "vDbIJW6@`fsE$EQPVDKZg0;k+uO}oZJEt@!SJBv0Wy-qralLusTT>MPH_q0UbBe#W4QppU#Ap)i$AJTGAb``F8U$Bz9FT}-lc8?5"
    "BnVruO-<V4Lb@K8olew_{Y8ZPhJitN`1nT>Gg2*Ir}iXkO^t;}WR_sb$J%o8Y8VB4|3;1~=;&fWM|L^rfcS9u#2ca@*Y&G-!j$;t"
    "i0f*tq8^i0g9-=3xi^}0yf)s^E1K0dO{s>y5Fr7G%BfdSu?JG?#gMw~<smT?bY%Z^=acCOj@7n!BBo~OSj;!+hFNk;u-uY-ul6YV"
    "fcIWatU&XNTzvFOZeCm%;w!DPq`dm*`$i8F_}g0+h($<}mCBAReV?|49+Vk9d9IX5(mOouGdIcV>XaQ)GeDIhC?b&rn5kXg_|+&5"
    "2UE|Os(3QDSC+1HY|{=6KC?!2&G51vj$>mqPB3*s8#4B+Dr9oV+h++u#MtdRP(ge>^>O|txt@j*`q@z_=_NY`-DR9EV^B>n>tkwA"
    "&lZ2i$&4nLNrr_dJ%Iv$mZ0S;V$-E9LbJ*;xhb)XOU>}c?oA@@9VY^c<e#(ZYz(m~R1>Mct9cZqj)gD-krF=>K}9@kDTO+7IvVvo"
    "T^{U2y)bGSZ<D&Zr9@CttAJ#3S~{z8E!c(B-i5bXq*67pb&0C$N!6r~pG;GN7u1}ow*_LOv6RIYx}a#%ge_s}9@eU|i?!;y0WVcr"
    "byaaK#dL+h6t(8FUO!Znic{?X%1r3Rrq-c3yoB`88uhkFn6y}Mat=lbRf$gS2JHvvv09Hs1ZId4x@%yJ9gtR#eA0uUhYwMF?u@X-"
    "8?9m!nqYn6h(99L%$7TgyOj;lB$j$N=}~Xi2k}5thn~@~pbF$cs*xC9unt6tubgm-eS1pk2gi#c5DQ@udP2SOptvOUvP6}!n$;Rj"
    "`T*`?9|5h;Nw2xlt<2V}OIF9DacWmiZ_25%#<#NbYBUV}n_{jjn@=%Vdh1)|FkCKrFH=^r$79WSOkv94R0i)mc0c|P5H#QsU3~gY"
    "Y;n{;rlKBP9;-`3Dc%-RdrbgMq#AxpO!?Nr`79Yo5ET-LUpY~~CkST-krs+TsG?Dg=$*)C9zqRky*6ddWcHZlstw#H`ExZbRU6na"
    "B?*(K>-P&9DPT|BW_`V|$psA1>_Jhnk_9eH*pgcFie+g!uT+b+8EV)nB$-;?%w=|DDb)mOAJh#bTqKbU7turkzbj(cy40OnHldhV"
    "o}tS9)^V%xVC<$iswfKX@nH#W${e&a8;m_1p1QPMLMV*48dMWw4O_vq9YtGGA1OOM3CH~aM-|nQv2&D?V|+&*#LLRC)=PwJ^@b#W"
    "DuV-<bq13NRG;d}q1%h0RGZLg(2LQ_NyAqsKG7Ce$(;1e_Tu!JTeLN)1EJoe0UIR1JKs2-u2gYiyjh_Z#qUzOkCi%i@=L2m43j~-"
    "4`!x}WMTk>=vE8HpSacXreVKpjF}#*?Re4$$<P`h_NDBNO<`mteTLT!1B@cXV93_t+x2m*ooDOUQQx+^QaPe;yLKGWK@ch>dh;K!"
    "0LS4Zp6i~I5E!MqEpeLkKAQ5XrY@AMs=+W_SDI^J|19Zu?Fgngp}4_&SOsQ-a6&5{_L{N-JB=Z_)JVJ2VIu1gP3gLzpN?Rt5GJ7o"
    "2I;o|=#&pWV5PN$2M6`f1yVmr>tcdjRm<xmd74Y?$fqz255W#Qk)cVEb5Eo0gclK3tNpD?yrM<&pBL0<jk)w&N#wlHli9bFCUv`8"
    "vRH0I>bu!kJ-0DE<7JEV#2b1@W}i%<aeDFz;pcof&4ZMZR5Id`9NKyIE&cDj+U}30>2XQfV~_v9(vz*L#gFuYOfRlvY^_NEBIYqj"
    "uYj^xtYtFi&IT-2nCpcOU-LK&CRm%^qnaUZgCD7;uoCl@rl)^@3-y}wHJLBJHvp^?fCt8l2Mm#VWxRYyFS(D#%Z=s+fU<fg>Gp~2"
    "?9_aj5ap!J?82N;*5*x)8_kW4l!A^*|7U<R+uWcA@FC4jM4M<TK{NMvc{J<Eg9c#OX-THp5=_%Ob$`CB)m#ji%c(gm0&5I8ya>jG"
    "6baxP=aD`B7LPxGyzMpC(?ksOd3D;yIR}TxTEiwz4Vj0YbRP^T-FqBFAJzTLF@WZdp)hxPRL_#PYJ>mMmb(B1v{a93d{`2tp?AH<"
    "7V;dp@Vg0m={e+T$pn&KK}c0{5+Mp3_-QN3mlI8%HDzuN<}v)K@xueI=4@{}8{*gB;qCX|pJdLgZK)?lorc|qQE!&!L`7|H*lnL!"
    "x_7e$fhJyTTf!$uym%;IY}9k*7q5L>2av~)oekgl2b8ZHTZ$}WGaKSSt<#Wn2y!J5Sxko};g5#tE#NeYu_<o}`lEk5pD15cwPY^M"
    "<xrkL6w<G1H*Z*0+aJzhMqsO0>hJ<ZJ9Sj_tzz~qO_ZW2#K2mX@|5&38d{&odSP<yDmjmM57vYRr!I6%0`50#7xc5siDA$@(xRXT"
    "UK6YQiXM~sUr*lE<-4_q*}jUI;bM(1FL;tWoR{YU2PWF06Cim(gw^(F0ROVko4A$le(rqheb+p$mQV1@|ISrMffk*Iy#c)J6k*XJ"
    "oPmIw29x%={Adc*LL)Y)p27YD!+}0=xMebKR$+l4qz;@A#}Y}^+!!4oX-%?GnFIi3eU?r0Dam#=s^XE)O|lM=&1e>H)vN1#STb}9"
    "y;09nI;ky19TeEybT(@X)%h{m;!l$0b{1ZFof)=)GIx`F%{rm6))))Ybi(C?xcD}NXHA*RD2B8Yb+QGIc(D7ObYV0`jwZTEWoPNp"
    "<{}!Uy@nq>_Yj_YWNU|IIsAS!X@~T42fM8+OqcEo8J?-^)Q~DV;TexP)g@NUr27-`G%=Nvm}?Y&isg+-fQF)(UO(=?{OKvTDq5n-"
    "g0T46H_r(<YbBW<Wmpt6SGItpRxNZ~UD2GfU*Y`FnGy+kuJa=urSH@WK^RMRKpVdD&_i^^lX0AqiipJ8OkR>Q=>@1(I}}OIF>A9f"
    "QsD*4Md~u<Ni3M;8GV)yi5*CIr3z77Ew8fa+rhu5@+Tcr%=r|D6{7RwO9po-Xi3iy3*yuS*4PI)9`O1868up;TL&cx&PD@|@K_B7"
    "%TT>g<7G)y)I6@)a!Vq85O2v<B9JfV-P<#2t2S+Hx^IGZFF51%@^%E<G5vT$V_qJQlKFfw6w>_L$U3eU;VaoaXYDV(AxZCVr3ZN-"
    "9^11eH6cBC>Bc0qD96w0;lZfg^HK*;5-CwCZD7e3YF**HJ&X*;L#)sNOB|*$%sxMmDgZU44kry3W-_aTdlyi|r3<khwVf8p_!BYs"
    ";xA{j;%|a(b3Y5}%=;odp#=qIztYr@!$;mX5J>B6gpFttktBe_OBxYV*uUT!9_3bVU5zj~_{1zNgF~U>e-ixV*M1Ox`VFT4Io4#V"
    "2hdZ@Ln_A>z|>dpV)B&FZTvK1$MZq%N8uiZx&V-m?65sx*_pkTJxGth(H6Y+{49pJXZZ-=Pl5syU3T(W+gummP+4GGuvc`Vd}OwW"
    "HqPOF*AhNqG*Qxorv0|yJ&*c>cBIvR;&?6e+^LnAR)g!+^!W=cX_6~RE|G3Hqwl#|cHv4Ec}1tybl-C1jBM|(GKE+KO_)-?%4sQX"
    "l&PSX2Az;H#mGM*8g@tI%ft|2<CxCb;f+jJ>?24m3@trkTFrHv;|0MMfI)i@#f4(BEX;~>D9WJIkFYkSTSn*?DT+zKj!kWms+i!~"
    "mPg~YZBIP0X_!^oGi3qnkTyHQp>&|UHH5;EoP1i6FDUJtcx#&(WT44nx1oIJoM+0HO9C;bU?IgA12vqH#LsL&we<YblEjk`%?k!8"
    "XG;z~S%1=6jDQe{9?M~C;Rr~l+)+5opU#}4de)iq<3Dpq5qvsDO$w56{UT&#tjs~@i=s<7AZeeYEUFA9D4ddLZx^z=;d+!c+Gkt{"
    "xSH)MfQK9Z-!t~jr5beDN$PKaeTM;bXwP0S5ybp%nFe-gwEflo&8O(En;x9EI}~=8%+D3fVC=^5SI*ME&2oBA&K2YIno9c?b+Qa8"
    ">VGCfGF$?e!SM6o>eFu%!*>!bM?-jWUAg}Ms|D8y`wONs-Kzz&Nz=JN+_}{~@e40&M(x5iJ&n3iVjTF)z348}e<T84&ofl;>9;Q4"
    "&`If(B1P}A*z%)m=%fEvU^R^@L`Vn!p7-o=1{1|d%W#BiH;%>>2$KZgRV0;?wu_F76w5=gj~)CV{{PK4<C_eU$gC}J#Jc-M0UuOA"
    "y6}^Vjvj^jj(Wl|A32@5O*#bsW|^8%WrxfQ2oZYw=~wb2UbHcB=L>hWq^m%NQ1*WM6QoiHtD79}C~#=WEepaw?C(Q{Uv?VSH(|uN"
    "+m6Ov?Yh?l_qf^EIJt4W>*0;>W=am7Z{bYw|G|zXc^N26;5Q|uEZExQDXOKsg(YQnY_fDYxPEvRwT0f?Mymd(%&6>}-8nXDo!C12"
    "#9KNC+^vUNc8)Au$bN2l(?MH#>UAuyZNpo===7|Jn*bJ+OeRsII8o)KkDbW`KBY1amEj13o=DKJB61T90^iLl_$YwD^D{<LQ*o3s"
    "l4^C}Tc{`|u=KB%vvnxICYV?QU`<$yOjYRtEMB*cq36gm$6jYp$lm-U(I!gHD!(dci*_W#O_X&xg@kral@d=m#bm^zp%%?4B!VQ_"
    "flVP>=t-qXS{M*TkXiDTqs?-GwGxAf1(4LMi$LOg5kzfrN$F#AibJ!f%1H%lP9av=s$yD8n~Ojh{A<K9<rGVW17~7Ua;lgi!W8@H"
    "*$%kXUN}d9O&&t#;iNCaW4WRZ$|<fQ)k7S7Ytn>#e{7w_PRfcV>@vpD?Bph=ktF8W48F=Mr~{GBsH~iVM$oVoiITS<lsZ_i3H73!"
    "w;C1yZYE3~I^03z<zerFbWZaT(Ur<+VVAlw4cMf<&Sfe{6T@ocJjV;kIgTNVp%od>2`3G%BLX|s#P#&_oRt;1V`tMeeSX8HF8EWS"
    "<QY3Gv(q2bilJinZ7tt<I1R>$s+b?;;UE?2lI4A&dMjxqaRzX<5;x}zl^JZw*PKFHZwxE3;lQA6xHepqGRp=B^Ro<X0Z`th*dC)7"
    "$#E}P4990DI%fQsP<wK7Y;c7W+s-fD8w|6f0*@|Tnmsu&0(;{Y9ShyG<g6ezQzzHlc0B5vzn~ejsUv7qNidd5**TfPJJF|K$rDGY"
    "d$Z=Dg`HBO*s+lxfbe#tgMvjP{M9-C^xIVenB2=m{Fs96r@kc-+7uyXaSyI%F&_4JBbRiFB=gzrD6`-=)RT~5`aMG7trXb2sFqyA"
    "iq?cs+gu>++J>YhjCw|oxks5c6HBAoVYS(OJ5{3jr5cuY&#f;6KkY-Eu9@o~mj%x=WP2pglvOfCx3|obOi`fDm%&!9YhjCpJ4tBL"
    "(?v*f_94ZyztQQ~GlWA^1oU&en=VC*%mkUM<dT-0>?tMJF+6P;&auGV?hCH{!4nkG4z3h0!{9t7=P}x`qaLAb8vMZ+@yxMiG!Yll"
    "oJ$Ac=CQ7&m%2$-rn#B51G=*{3er#K5n0@B8sM=6c9Nm)j3NBm<r*Xd3Bkb?$dYmnVa;W<;RXM_Ddid{xx;kO#sK-WZR0$%OqI!h"
    "i4X#-yjKAC4zU9^twh3ho^Rq_ia?5l5b|R)zkz+&(bjnkpUGDU6J?QiCdrOL89r3P8GP*;!75aN@`79&4c<8L?sL5GFTWz#>Uws3"
    "UpIaKguj_*>0+@*4?}zsqeue3iw8kMP?=NdEEocPy-vV4tF>;X->R|vZrkzjNq3VCF6R|Sfiy?S7v))#J8<>!F=exA=JLL@dr0oq"
    "v%s08$hDfiB~733N<M_`Z0KovI!NxvbdYkh^YNdDgO7hE8I9)PId99?Hi~XofTE;~ln?RRM1=VC@t^x2|0sYMehrp)-)-JAmd^l^"
    "Ms`NSvst1olDRdDbwy8T1GfAsgcg*hP%DRUwqpHIX5w@yL%VX<%`2&j$hieRB>5g@nPP?RUs;T1e2sFwQ&PG$oyT<^%5XnotM2Vv"
    "Z;pS8-5nvB<b}^6OAMVg;ql}yKv02e+fp;3&Uea9-Qd_pDl~P@6CYAp)K2_D$fg1-txQUL0-l-PsbzlD-m7QQ?=!cd<wTu~S7NI9"
    "TYL|58CQyqG}BA(cxHZ)TY4uMjxI0#Y$aU;pMIs+pMInLsy7<Pyi2^8#WRy;%G!HMRzQZ@!1?$`$~r^|uH+GO0Y%Z;{}4p6x1L|9"
    "jV(VKrq)cc0MdfUbxW*b!6LEbq^InzN~>WSnPU`dF=%UFps+x#E;x>e)+{J;%UZG)>=Qj5$y^kyRoj?-7s~i-s(Al-G+@tvBV{pY"
    "v6A0Z>+{^^IXK(?kA8tttCTXw81rNVgXJWmF~u0JTNvqJZz5E-RP2Xo^1>j^1B2Um-`|YiEwNnwO6FD|D_I`5+u6Jz_9kiPEZ4r4"
    "`GH%Msk(>cL*MzgEZel(uPN{?XGCKCKw0VG1W=`O_4ED9ZIyx$E|NG(R$2*l)v`xe3Br_;M-%&CYx$uQvQtM_*2*b3xe!^;YKud;"
    "GPhV^M$D=mt(r>GvjAYO_yu73g;I|8_W9cABaQT)$jj5bMJ^+moKDW$^e@$;#A>ea?kx+AqhRb;B*>;u2-Dm4obNf$|A2Q`un^LE"
    "Ur`gR?sSFLvs4smkU}-_6hF`ZUPoXVq+==U%U{S~ShU@hQ*-G1c?uHiv~P@BoCjKYXBV+k($}&IZ7>f!`2!+3%FJX)4l2S#P}oA="
    "Ng1J$xqRn4nzsd=Nz@UAy<r<gac6Q=54?{JBXMlZX*~bvC*ghkuWH+t^<%Krfotx<Vqd;3%D`U!1*f)r20_LELxf2Z51;t{f*pZf"
    "5}JGt7K`RSFv`Aiu63p`;eEEJKQ|U9w-695)Bcm)UlxdiN#A!_En;Aqc}NP!J>dpq>5eEa^cDk~`<-jq*AxgtlVd<BFsPY8x&{!X"
    "YjBOA_pFX41LE8Ok?1nqe6vR}7!@!rmce!J2C@IFsyd@z#89uhLJcCX6S+Pox2Z23p9jM|oK0nhAazBGiq_lV*GKZLm`&VNA@A7`"
    "SG>p@L+Xu(RhYD@e2oSiU;5#k80J}Y)sK{#9J_FDG~wt+k-e0h;zXNOz5pXPBoH>^OjIC6N~AKQjCyi2;hQbQa|<Ej)1Zqa9BVm|"
    "T4em}<pr`)K6CP0%eigB^ISbrmo({edA2C{WDbOQ=}m!i8*LeY<y99Dj7egia{8(K02=hZAb6&$a<1#nG_Q4QH!I)8Th|FzZd@}1"
    "6ZBb`)oFMu@h=aP1&hH}y3;Kfbi)g}h@%sPgV9jrInz!|mXOJz`R26}OC~n6lbc<;K!SFPq1-_3I3kZvM1i4)`0e>O&@kpPrX8E8"
    "9i9nhaT-;&<5eenM$7CCCQ8m{F>a19wQ`G<ELL8j3}nvFHW*!m7S=MbWge*<$cgW(Sf8A3kNijSX(;C$ldOuz&bqN2HF2j;u#&JX"
    "HZNAFA@|6zEPZ={_F-AUeMc+Wn+b-_Q$#vkz?-C+j@-IX$*)C(RZ3<PfP|yc3K&2Nm=WT1k+{h&f+740^T9};Ljw|gi<8{k#v_S8"
    "3!9-sw$;eB@MhL+afHj#E!`}_3j2WNVFhs(OJYU(<`=;cj{8f(g7@sgk(1xH1V!G>MWd4*wW%&;{A@3ByTZa$s;c2XYSg(g64UX<"
    "xUUvO{zXN8+9{?>Y^eo<;uLuT<gWHj;4d;Cnw490tA=p*PA|c{sLFG&aJYvF^gTyamlFwiUDw<$#9qPXndIgU{o2pz#XO8jYjA59"
    "#12e3W^kN9oB}Q)lTxwOv!5z&X?qfBM!=NCZk5-tI1DRkU<A+fv(ZH-q^lVwet~Gt3BRzxj&bP}5`~UB{(^F%Uu0ZBj=y1Cc{?9d"
    "ItK!Ohgt^+ok4cIGG|kvd_mkx-(Lzw&^`|<PsOp3P%<1<rZMM^Sfch%6|?7+*Sz^m1(+$)nRSbxBtWJ`y50|1k74!01nJe~fO2L?"
    "`xeUiNkv<v6jfq6xuD+ar!oK|Cw*y^Wd<Y>k`e<&eT>I_XwYbwD+FTGX`j;#U-6bKlkH<?)Oxn}wupF5Yn{2={Cv%dx!lCy*J|+a"
    "z80Eo#I5l4859(g<K{jeQ8GbwDVbOq6w;on5JzGDNKQ@ein~DlZBu;1%uZnGZfOoFA?@ML`**)@J%9W1AdTQ#+9+5pZj6jaE9dc`"
    "pPh}n0bG6|{q>7!aZirI_6(Fiue=$7-sbLNWs%`9FK!#COp$=;K7qf#=}g;5MkHU&hIB5e;GBe5L;4mYo+|&7yJVBN@X=__q3f66"
    "VbdR-HaE!<HN*vcR(HC%FD<N4=o6u4>f9gVoO*u|h88o6MGT{O2`yfTYRCCotiq{v2rP1sSZEf`EKd?EWUNHttYtghpxlDJsuB88"
    "K<T;d3FYYLG-&#T-=#$<!%+a@f@V4NOWncf5fq3>lew=2L}bHqp~p%ma$2hEW(*{vt_s}?7G6BEh>U6m84(vkmi{8Ui>$F`5}uLT"
    "_a=WYdh`0|?wgUi+3DZY>frMo`9aHb9?x&i=2pDL2?&J_O+{l_fbgYPFy#=zEtt}cJ1e7Rb|kmv7B3YAZ5tOYuCG2=up~2qqM!c6"
    "sQ&mz=;Ke}^8^RB0#+=uTIy_uGEMA+xh`vOWH*>vPTlJpx3I&-A+UGpdy)c$>7{53k?HGrwq+_!jssj^&`*~9wbbUT+xEWshT+{5"
    "u6!@)A?}TZgd%^w2<QCEzt!RBE}Y;F-b|#R3RO9}5O!ZWYb@G&MQ7IYJCoMzsMD#s!Az)w<`EP^v@m_G$W^x^d*WK+r{}mzH-rG<"
    "=iHY}%1Wm_J4ISUzIAF2EiT7@OJy(|OD3$v6}+Dl%iGuPQ5H^WEPczXyu0;#(C^f{+<4%Vgukdz-goP&SU;8BXVgnYON#C(gQ9f@"
    "EoWVH_4Tl{<OxljO*1)k@Kue|5FhB$>oiNa9saY?=&a8`1=4fCxA}t!o{&gq2fkK~Td;<ix)ul})2{dWn&;{pR?i-z44wZg74&rL"
    "8nhww0hJ0}u3I4yvI3vzt!v|+Un+qDANbbX3Ko61Rj=Xh*N2VTt<o{-K@x|eXc|{w2N00(MoG)^(&!4L_jWJsHDbt%$^Futpq`2P"
    "i(5w2&EQt1v{DO3?(kB(m+}Gw&x65tJP*`Pd<LmI=sTipDVZK@P$64Jhq0T{$7=6Nb?tWyrX`g@x>fPAO4#rB5nMSLhW*t>^(pv%"
    "9KNJNKYAhsC?B1H-~-a_nD>^q-iEyw)LZ*%y#mP3aFJ**jRmLYIFI_qD!J6|9Ui{M-O2}tdpo=DTYEq4AH6*SJ`Uf#`pgTL4?z$r"
    "^>7m9F1!l7<OULP19R3QavvtS`IMGRdlm<${SYQOdB6RAdENYnocpHv0W?li<Jka6&oG|H=cC~Vu?iR5!3E%E_9t%2hE_^-7G=;w"
    "_gVo8PN#g&LaRj^d8_4{{TFCShlMtmC9Nd3OI^?&4JYB5pe;)_V$+TIT78YBh27GVkI!H1y>C5zcX+t>>TT=Y(cWR%F(#Y0(_T8c"
    "09X7^B=(El_>uwvlN)JsBs{$eip(9>kWzS2R(LXeERCHaynHq)U=}Q^id67u?``Xcor8CKX&g~97W6b1X-8q4gEABJ;oh^>(eKN7"
    "i)E3^M6M_-LGFhAFb=uh;)z;hhe}k~UpkGfOwJ(r1Bd457&O?FrKYf1#6VAjIqnsuyEBlfeGLZo+GV3ALUB=BSm%+iy+)kv<&)O?"
    "y`xvJ{{cVtpT2(epWf{qz1@HP3OfO`Dvo@+|LXhKhc9>NLopkrZ4^xOrBM7o8ENh;yY5;kVK}CV`$_$yg!DDO#Nh$;YJV4<(y7^@"
    "B5g~rPuM`yHvr@y;JkSAAmV-_<O0G@jT^4%9R%=w>cG+aS5KcGV&K2uGa2D|@kVBm+Tv~IN4U`<Yxxlj!~O8}=^vo1^3FwqemOLq"
    "qMuXi3wbCS2K~O#M$zs_x4;O~jCZcm+jHy(Jfd6D@S8}*PsJC9xAZw2G$G(R!{93F;jc$tGiNj8_=R7?d2|)9pAKDGOF}8+;wuQ!"
    "BBqvIW}-wW&NA8@8~HNk@lh<(<z}u?EVe%zyl%`%=n1s~kh~N&>aatDwaZaa2%TJG%e1-Y0=5P?GgaK8p<_1Y8)BVu+R$2}nbZ*-"
    "Bjvz}sTfj<h}0DT((DGy*7dA9h1fU<Z{QVyhhZ4Qs&!)+`pT>l-Qoi=FTnFrXUiou%(7Zt@{ncSz}B@kUNyxacqtp&@MhLTVd^Cc"
    "ZZhCeCN~+Z`r<rqIml+$e!bxr25%M<gmy+SP6d$3J)l0A_Mlf{#rX=Z+LC&B;sf;Ndvd*Q2V=gA2HhN^r{YZBCMgt+bo;^CbPKFx"
    "gE>h}Eji3WfD=ax|B*1Qs7Uyv<j7{$0Z*Onq_xmKp-GXFejbrCit`dThH)BpacrErX<l3H50#?AB3qkvYPT^Q#pF9fR4~{p!wK+Z"
    "nDALfN7$O-enJ>mTBoya7p4VOuljQ5r`DUDx6l0o_BB0+?Hb(c=s9HY??-(Q-Wy;??I40vmu13#{1DAEtA2X4zkATy-8*{m_Vt_H"
    "{lmSdZ(kq2PcE#0_rPo#&(bIt5ULln|1ZE-F-;W#PK4z#xG-&sp8JnHi@R_@jz{A~)1%UmDBxvDFei$tSTykLd)cLgU;~A|qJKs-"
    "h!Y+0cT_}*KSX&<>0bN6r{BJFr8L2QO}RWy`4)7@&0V#k@-kn9Mg~C`**M?fly2*YzWaIj^YH%jV2&1HoB<O7=fi5Ba8_mPK%ahP"
    "J&WiRIm1$R=Lv<T;C8kEH>RLY)#@MjC$o)ZNxC?HeL-wt#;cV#-qdH)A#@2YWA!K_up75r6p5D_lA#4DU?{h^SCL|5d9SJ>4q+Y@"
    "G9vWiv%-s=11w5?a$0`aNzNQnBAyFplc_Q4?2UI+P>fsprg-Pcee{}^GovHlwy1Bo?DKPVGKeQ(Xx(`loee=(t&qAswePAHM|E}$"
    "R~!Ik2kn3)g2hK~U&<SHr5BKt4oFs_rhW5<UsM%KA)1g#(WBIEh<3sPq)e_&mc{T2`TF>xiwPDQ9C=9eN0CyYf~<SLJ?J<qZAd`F"
    "v&6^MsSKSpXL~s7<La>qqBADW%G6o;dmQJjF5bBJ7ww8dvy;cD64r!2Rep8$@y}A|M1GpU;Wf!|6%Kj552@VG!^7YToaYE$a^op9"
    "yE^($q|FhTOu>(;?w41WsaWa(<+^M~WC@BSgN8o>LLqu(>53^Q&c4>ec07e6mIP<Jnu>~+!|8ZJlC1lJ8)0=dycwV3&b)7*Iuxl*"
    "Nj1!pUG2UsBG%x0CS8z8{rU4SPbd&E-!TPxqgxlDSA3;kPeuP01>%`KIldM(<4Ko|Yxlo?-u(Jy^XsGg{>=$|!euzl4Mub=?ZY?r"
    "CJaV%I>L6gPj{0}X5%=AbM#Uf3}d<5tNXHQ79uG+02^vm-vh=fsATrahI^@f+#Js_kU+REv%vIb|3H1)AK?637Jqgp!H1IE+J`;q"
    "8LG`YUcG_){ThvjxZaT5t6h~r4L2#SL)hJbsI#%=s~}Q(zlv868}y%VWIaRJ6#Lqxlh+I=kbpaaL&67Kob~JpNtJvr+yeqkH!I5j"
    "H#8|7Rg1b`rGGqt@~s;^<#>)oqek|vDo7#1lJq<@LhaP(KRPkuI$yYXY)we5(}~Zw9@tk&1<6H{t7)&o>NpCKsRVXAuMU{>-+GPy"
    "BWF5VAzJ|*nj1AbRd&<^?);<HNl4i;yxWW}66)!{RsPSHWj(^O_|MOztO6#CG^cG367O(JNT%=t8Su~4#m-{QrCpWNITQc~E=^r*"
    "0Z3gq_w?EoNzj9je?;;wcmsa?XZWSVcnb5BkfW*@iE?2ak!2!F*nwY4-z7m##N<nu(Q8O2QtGf6bDkSBdm*M%6c2DznOcr!Jn<d9"
    "*Y~nHa8+7Gdld61?03{MtkMx^A06>1ldmWH7if3ah`O0_j}CmFyeXDC4zrCW>}=&gj+GN`ZbEX=1c<s5jU-n$)3<sF3eEVTyezCJ"
    "2;PaC<s}5dBxw^21bBu{K7|%VOVIFujwpLC!U3fvO7yE-Tv-oQOtj$B<rHqk0tkmB(R8GSa#@&NimSqn^#<ereDKwyy*F_8!y&M|"
    "2p=lHwuL~8O8rIsw_U7_<a)de=tz@Nv{>zYbDT@KsdZP*&|N#1?vg82a2)q#Rg>fvP`0pDcgk`NTDQSeX?C#kP7FjW!imyM2v#M-"
    "6X~3HDlWRpOlsz6M5o!b;b+kbRrs-}X#s${)5*vGib<uBpz~yC5oP5Xq(y10!F@b>iS<J4$ttijNB>P^=9f&?PpV4%EGbb&U-Bge"
    "NTES-5JNvD_=Zb=T-8!f<)HIrb>ki|i6AT6S5q(*x!dq7m1j&rNL?1DnNY&SqA|7)lb<IkgL;ed1rek;iu>f8n>r9cEXBU9_>6zt"
    "#8Jfdn(JBFC`{GB=Ze{~x+QEE0pcMqhzg6$prqWmGtQD-uhz<XUW@kR6lB60=`H<SSyv4rBk>B^b`apToCiv~kI}F$y1GNxenXr4"
    "hMsUWYABp{ag5t?#UU%1pDx=9*w=Wbjv7@&_q75E#DkZEI0W%7BcQN9ax0$jJ*!aljkjEuv`Om&iBO)Jh{4ei3gL2{#bC$DKGz=b"
    "wP9ST6AHFa++|j*ErzZ9gyxad!%1j>L&0I=s!;9IquQlO@qovwC~s`>QjeF`x|O8%W)Og_;rME4AK3hklmQ0alBEk;k24}Gr6Q>w"
    ";$BWz+|I~<NGU=NUO!V-7vyPuLN~5&HP#=r*!XpdJ3VLPr^puoddV@%h^C0rV73~70Rf<DHF@KH?IDnX=+2)yU&EFCBJ7j8gP&wL"
    "kUv%aJ*2C_B%~BI^cKw=P+i>wSsxR85^Kpgp$Nr@5R`>#gfDG_*W6I8ExPI+vzyLE$<xC$vXtrg^9@<K;<stk%2<r<kc82+vNOH$"
    "f@<a*#NBtw+bxAH$CE3?ue$kkX`zG+RQiI`0@Y~BF_4`Bg%_n#BGa+9pA(FK`#8GxC4LIfbqKY_b#hDM%`#(&irh^Kb-26&Sr<p?"
    "Q22@#x}Oi>l0;=fA0m>3z&7eh&gHX;svq921C_Qa+6E|i#fnV#<nAnY2^r+<=Z>lnhZ!~1A}5MsoyeBGg8Y0-wd|=@+Lua3I1XtN"
    "?%%)v_+DqkCLxDnYPL&{>5oH5$5t_M=>>LA{DCbq&=EIsxvAI0ZMNKtDEvTr7?*RBfxmCLLfrt{0u%@pejsyu6h}e7GQ|pjTOR>o"
    "fn?hfMjo$-m!-#0UGzXg{VgGNIoQs-TP{bQl&LaDwQQG~lhG)q*xyR!Dnu^q=2x|_UaQwP@d9euu;2Wu{-7SzPw7QFy251|Uo}=6"
    "8;yWou&YG#t8fEp2KWVLY1V6g^(Y8dgPMNPXnysuv+;0aZIc_CgSi3j!!TT3=UV&%+wgn_;O(_wb(P+dU3!Syh`;J~PuJGhxV_*4"
    "?XN#Nec0{Na}PRAc*;|e2d58C1$ZG7Hj&)yd<eVqBqBScySx9&+3ADv55Y(9d=#FILg(GSTZVcYvU6n?l_8BxE08Io?q=zx^v(6@"
    "=#soB!6}=kBiMT;6}-7A9iK-XXl_rg5#oUSOY<g0=Q#I-It^*eZc0QA<<n7TemwxW0Y$aV^DsI)kDE{pf4xZ?*cs=$X(I2QCsFTj"
    "wnu%eE%Ay`>u+{J6P0c-h(Mvb&+zb`M0B)t#6|YE4Tgb`J7}}MHpT!>XK@UH9Nx?D<tRr(n2E2=hN9s)>cwWg)$yh5p8TkwTq6hz"
    "%KGLQQXH_WUN<THgATvyyF9&bj>ga@#q(x$ZT+Uy?2f=ADi>hsD0?k6Zq3H{5|)5IJR1Zqm_GbX`MEOccCnhM)J>_Xq#QjN-F|qv"
    "N&k?0Y{=qK6Fr{|hSnSa;T8Fe%Yq4%a3HYZfJvVXD}1nQwnG}=<{x0_#0jJ#S8Eflfmo%dVf-Nshnr`?7zY3#YYb_D2!|e=1{&DZ"
    "Bn12nn)TEed2RWk;~yq~LjPcVAfR4wYp1wbF^YOZbLO0iR^)lfnArw(7IrZ}snAfk&v-=vgB6?;hf|!n2hADWr6*+Q5mi5E%%R1`"
    "-CC?a{A*jRLN>btN~#k&n=Msg!<e}Tm?54@IdP<-m`$6H9zDXl)Y1?|GLxDxHs4(IV5yDOdLS3nSC3A^2OBljPX|X_*ut)v?{kMF"
    "nQmmdvTpN|ws6{gN>CNFDxc@C&Bhx+qfuW~pkyD`gSGWW&Ei0k|N0sf2`wo|_4WFC22x|av2H<<Y#NXR%el@lK;CNnA~ediVGrKG"
    "%<2PU+G-BXI<IemLZoeGDu^IOR64V>K`3#{)l3lC25#w4!7vo1(TyXU_yzu8QJRSx-XMLed(Cs0geTY8-GC^cc(1kb6w*GCu3VU!"
    "2|2ZdG0`LK2dQB*_ENJP)Eik;eDxq$J*{^X6?eOxMzEo}SUp2%T#B2jZ_eqpuG39kitR-7xY7^1aWk03BeN?!T-lGBy&ahgk|vHf"
    "3dQd?<$O1c`R3h&bPU(jHI%W~10&F+DtZuX+}Jpn6^;6moEmHNd5LXE&klc{LP8n#7#5N;ewnqwbEvz%Mic#j*8sIpy_i9haBZ#H"
    "47);EkX$d6f`LG6Lkj^W?G`icERzRVzN_VWnT>+iWQzIQ6I%uM;Q|*V5aI6-8j?xWZo*RmQo)3tr>e~=5AQlNU>a-CUuK|^Hlb0J"
    "!Ux4%^{$l|VXvD7)3d5qCc`3nr4`@pk3KYoY^h));P1kMpMjHUQ3^|fCTp8KFA<X;zjCT;Q?Y{z!pbH81$1lkR-#(SLzO9c(|!rj"
    "siu~NDFaQzGg5qM_#*zk!p#)P(s$iT)M_D|QcuJL%a#>$(!9s6pW1%bY&Mf2VWZ1DJCurL7%M*7e$=V8JDIkRiNbNUDHKz%Ah@jQ"
    "JGm~JeUo?vLKq<Ksp+RhTpH|}9IW`RM_a^sZAmtf*3HqFQq)>P?-Q|bHCk?y6(8JDR?JzoIpU)|P=Q(@ni#mvIgJ(ZOu{aFS-VkB"
    "Ehl4_5c|S-Bv&EM<X9{hp|0XgFV3#@XT%zz+i|!F??fDOYH}g-nZ-Q6s5wLyiFR)@9?jb46`>5~$+{_hC85(&DXRy<n|>IN`g7|m"
    "d30UNgIonV&0##1z^ZITxSd53uVo3VKr&nVf>Ks?UJdC9{f<3-2=(pV?yJ>ctwHBcQKJg?tHPC3IOX|kEbQXk9bV@P6U(4a0B}I;"
    "!=+9vVqcfFA}NYkEGUEWh9Ra%R?1WaI0%iz!p{<84pCS#BJ}d@JF#4oE=WGv$f5_Pxj5uiAEH6p3N}r-_omc^>gwO%z)oBAvZr-q"
    "f*3D-(9Es9%`=~?d9f*_ADo5=q(M;G@(t!e)f*1$fsRS3xy6QR=(<j>gEqm)BY#P0#u-Y;m>p;-M`wj%Y#~=&QnEFticd7Gz>os|"
    "MlI<<vq@d(AaUn)ic%k`B92yFXswLc34{I;t8YoVQb#a8eM#7kfoq7Ur{Uy8o%d_T%3T|O8TrO$!W%*iXAD$G@U;e-9u*TQeAF}%"
    "8G>tFfZ{~5IZQ)Rh(RD(L3gta&$cEBnqJM}{{w0NhXJgKFhs!gC*{nC4}cf{TA$Z4!s(515aVNGsuV)f)9a0DIO5DDHf^U)E{qt`"
    "P3iH9)Q>-2k&1lM=Hd_Jagk>*v9Cg#?l_Ny_Hdi62xckP-?`h;y6_l#z4Rt@8ynEdGh)PVG6WzDamyt%G}iF{u5j;jiQTyr=!0;k"
    "Emtbe)r*P(=Q=FM2)s%uX8UnFnzYH)7I5n*(w>XI6a1;UE8CAbeGr76m-Pm;UF}*04ObpG>y-!c&8pLYL-jiT-H>lkq+WUG)G8a5"
    "RRXbsLFoaW*V7gWyb)MIR-%h6f^ZT^(8EkkePOzC$>(QFI@r0}!V&863KvYU%Cegib#y_8?I2sqaf&+0Wpovz2SV*89A6j)zW|O#"
    "1OXlm@oWkR#F$kTR?#t3yp*4GO~KdPZF##2=RE({fBN65aDoPOLr9<sY@!1a9g$H05bWgS^02pH6b;~ju7U*MyrqVl`LM0cS|;h$"
    "4brRMf%Hrb<C653(AS2u5j;S^EU)qkNU7GYIS(tV&LjHoyuLB5tX3NM?~zTHtJQ~2qaHLsfmF3#S*@-)wG82{2vnwMO{`y9n57ii"
    "k=96HS^gB$4eJ_gabilhAD<=#<mrSa{dC*;m;d7=vo5}iixM?W$Uky|lVTj4lQ*4ny8DJdZh!ordN^_<)O+H7IqL_mD|u8+jLn>W"
    "<CD<rxZ9N8+#*N27;8-gia4q5_P_qqe_v3X6&4sjy;5~5>LpjRN#A<7Q^y%R66;pfKqxu;bJ%u|#-n(-0a04sTgHQ}F=>e&wsY@*"
    "N$y2hes~V6;BJ{6W}b`3;;<|xdPz6@EjuEV6(bUt|D|i0oLZ9~vsvCut&wO&l1<Xj_(Vw#(Rnz~Dx(4vr~|rMloWUbXCk9?!a8*c"
    "wU|-0LbrR%4yDfZgjOf~^ef$iV)Kk8z{-4nX~13b?*$bi*VZ8V%dc6m3+9Ame$fQ=xq@i*HpR=?L$y%DS|Otf*=ele$sjmO5WdR="
    "?BwW>BooLYA`c3!niLQ<_BZcxv1t!Hv*8(g9mpBO2N|hDJMf8YYC(U|ESX^FDg(u>I7fH_=>@;I)4YfiwM4W0Ew(nRAA-q8B1!0$"
    "TcAZC1{g7>=?YW1HQWV^vc(BN#O^*14mnUrAhZq;qm~A;91{}?BRO&WyFw??w78LcPRSS#kj`Uut)|vD9D;53VJuRI0et#3a_tS@"
    "?hq?3M1RE3B{v(^Yl(W|=k_ZS?O1qnrXT-2L9#!H&)DuyM}PU1ujD{13tUPZ+*XG;#iqlepcBec{DfpAQ^<b0$dn{jgQZG7D&!Nf"
    "tJ6=R&&clZ%pww5m!>PvgWsOXLY^Vr?+rAX%e;5zMV_vn$7y8!d{&bNfKy*V{ZD`DQAR|Hnv}N)r=ewcuEoeK<VNBcQQ>O<w&@~5"
    "84{Ff@HPmvKW`s>Mnz8Hy1h%z{D|NIRZZ>;f-?C7X~+Os0D#pH4yz$tN^K=-vy&pGpiM4+TW*!SKFgVu85TD*k!_vf1Xr*cQpzQ@"
    "TBWa|yM0SMhH>b7yrR~Ml20B>jgE0@66bQV59o{{qEK?Ss?b+S4Uf+o+d>fU6Q=N#GaOdl$T9J1(=}wkn-cqr2Mk%VEshb!88+LB"
    "Y9Qw(F1i~V{Lt~}I_$g#g-S^^Cl(}>MqBPGI4+jgmb+0~x&zsJ$?n)b^Am1<T{T~?-`>83X8Yc1V1!QV%ix-&;=8nDUx^yrr7eBA"
    "X{td}YS&t~TX+yB`k*~2CXtB9bU4Dh2uw2E{vo(JgRHp>KM+EZgr?*oP5$ylu6$%1p{aSX)TsBg+C<33b_tSvNO}M`BD<R<=nSW^"
    "^Y-<Ny;ty)MFg+&?(pC!3?}V!1ZyDGi$}Lv5DS3`j^4_I({u^OKl}rd$0!iLqv#z(^=`vqy3IikRB(?%wukYP`F_Vk!W&ii)e%ao"
    "OP4-;_)z_@S{+T!R*;*vMgoI|3OC+^{TCF`?9iHk_cf7alOtzAmQ7>^rogfYL0Rh#ZY~1h>N0DpOr0VSM4@`kxp8hbOR!HmKLYFn"
    "D)bybAlaxk$zgbH13BpA-?#Wn(ZElr7)o^^*72F@6kZqbi$;5*BE>BK&a;Fo#?}*(=Ag)Z+K+&XLsFdjo80_M%Ey2{A{rR|;3sjX"
    "B4Uq7MdPE~bF*9{Q%>lFsGx2dt-=nugD9>D)PVpoDaXM9{uh$ues}%j4gPt4^9yPr#9Q=!@7dvgYyZu=r|)QP{x%|&D=@!Hq=p;{"
    "d?kpZE?T5(NFXwEDlR@IQI4tE6{oZkrQwv;rzo+mNTo(j@jZ_35}&cf5pR!v4-GF>!d#Vt>3rCB^pqigmB(3HMZ#qAqE6;6pm;B*"
    "8^-N(QRrI6!O~9Dl$oLt0SUy1a6u0{&UZ*XyZ6?0ke|xPd?nLb5g{6ht$2+sli13Uck__?x}eqMchmWgN3UN|&I1q_McMJdQ2)l?"
    ")Pwtj9^9lV($gbSjYbLL#e(&&Z+tEde}3;ClE5O@HDbv|ADADAT%~_tS3+9yxC4iNQ3TzjDm1O4whZ0=136-Agj20&>{o{5%0LL~"
    ">b$Tjqjd=25%(RRnHoipIrN6|9#Q{zgd+1<YOo_}S+|9N9*S{=j;HKEU6CwIA`#7%L>?*0m|h)uua1a0plu3N^<?uDsR}s06WU9u"
    "$Ka29Cn!(Y;%4xV%uW0hp@|)gWK$s{<OQaC$QIeLH;$(ueL;Q%C3YSoxGSC_MH~L#SC!?P`Uzo|dq<0h765$xBU~zm0@XgJQpfYR"
    "-}*MNC<832)CnAB&XWb|Cl%v^kDLZxoV=mxE4pm$#QI`PIlWH$B47~}lvY;0KvEQk1GdvESp>Rx0*Q!9!DR1hGN)y3ULQe}<uJ)R"
    "f(%*d?}?ljSd%(pX->NTm=@iDuT9l6N%JTd2y-D{vnCNGwp%5RMVD3avWu?3;!Eb#PvkwG6hA8yR#Hd6w1w#cOOj-OSCm>6{7)D-"
    "XpzY}%mZXv58^w-bYwK{riLQT7=D$UMkJ#FG=9sJnDmFcs44K?t|AnkR_^O=RrPjP#LV;1ey6TWOSQ4fw~kVPI5A`DAykyqN%`Sh"
    "3<kodYrv42W{N<a(-kM|>y`(pMsUO)hyc^N-UDez#BWd5s5p&vBG}b+k=+t$kI?GZ3z|%nElIogWV?U&ck0bHeN&eai_2A^BI;4k"
    "Y-efS2rMO%Y?^PB%ODJIbMR&C?p(xAqt4Kx=fYI?t&@0WYT3>DB+cI1p<8t4)LGF*zVQ8CQt|L7B%66ybAEbD!T=F*Qj7-kBO@v)"
    "<toY|(LdWQiU`i5D|%1h=mOsaK<?OFp*83Aw5zUL&jBgED4-Jc|HpatePyTKxNNLD&l+e-v174WoI0bfpf7QqVzo`X0E}+FbD9#w"
    "Oce?Ej@<c9tE5LkNxF%3OAsP~@)cT=12+NZganKj{hqrddNUP5sI;l-ZGEcSAgw%QZ{A8v4!c#I62<qW>@!W{kr8bTA88#hezUUP"
    "cSnW$uIG+8ev=sNNTf(4=G~zuyG438wYJxhFPJg)&K}glAyLPv+Eh2UTQ&2kB;pdp+deOFDxw~63u?PRL*%+=S5tFj=#J9Fr{R6a"
    "c|5vEMTR(WS^`Hb63Z#t<vU`S&j{wDAFEd^(Qc<CTq*>VBKYKkM|_WSm{oErK1PnBnwnDd)iRD|*IQCu6xp=v38U$vYFxsurS`Xj"
    "h=iq12W*I?LRZfVaVBX`@T<xU0Kj6u-IOb=!(1=>S>jNiAhy&Q0wNs#Jk=ZWmk~)=(XG|oQfQshl>#wItOvwrV$6j&zaC>_J)yme"
    "#VPAuaG6&MV%U#(e}MlE^`Ut>r$|-;|CYcbZ62Oh$p59rHJ;<eTm1I~H4LE`I@ck^zvEb4b}sjL<0z92aF4#2XP`h_W2d^ZX|uTr"
    "E%Rf}v{j=lx%@BMK2d}P@!KWOL@>5%=d#{(4$xks>Ci}!rg4rp)44Z6o|1V({}c`hSPC*kl}<n8UF&bEXngOU(O211A~<R;=2%K<"
    "uF1&4X?-q114U~h*A@X6v8*KOX@@$Tz3O#&%^uy`c0QtuPhGH?qz_2$W>fh@upT7~N_6^(bj~b`CJ}W>5D#dI>G!wvo0JfR=$c-7"
    "u`f_2e-g^x3UtxrJ~7c%?=%|Z^I@SYIqsyfqaX@M_1fp4W&rImDV#NS!W4F5+Asg*Pp(+fru3`VAP-(DP7;nwhNmr4fw4)ivU?A|"
    "&Dl~}bw^p}Sf8+^Gz!FUU+|A6i$Zckw^XCUK;%2)yd%<nm28{$gp?0a%9fDrRYg`=V>GFCRHpM0?SuqMuPpE(zA%i=>wQYTHVN1^"
    "bQ)0d$&#QCa)s0MEpyt51$7`76;t~z5m}3}SC*xZka`^r`8C~0Z5PwCFC5co_VK17LwzyZ$jrIAZc>+Ad90o}K4uy(Cr4C_vRbY3"
    "!S<MGzMMK064h}*9z6|C`Lgo>*;^SZ6TnAp9Fd97foQeVFM(>gUv+?vqC(IwlXQn+j_D-piySq$5+oTcJ4TsnC>gxz7lpw$syRbP"
    "4x|npzB4o?j|oj7<!XtGi%Y3kE&7Cg-8L|;?o*mAkzHQv4aA2{%|poRicts^)h{o9cg-uE^?SrJZk!+RiWuUJ^Za+$2RFZ%2oOR4"
    "1_C<46p0Uz4T9GDnnP^CM4ruUsCD71$nCciHq)MK29F#m1|Jq_2P`;p?-!=rv{YeZ5xD;4FaK)>1v!RioRb7fZs?HY{Of=DZ}!J5"
    "?pRdv`HXl&az07;zYvRH{*dTF<uWC2PzT<&P$`=_PebLYNrWAJCHGCO-8r-J><U)vRqx&!Sw?7%g)riQ6lpSvpM=<VLXTVJ?^V7G"
    "ip69u%3ny_+M^%<lD)zq<<aS!_Tj{fOQDbw<$_k)wcc%w6^nB(;VI#IYM93mASNetC(p$hD~i4F!rxTHt*Kk!KQ^{<0zSnxTw;0C"
    "+U1oLLw{{GL*>S^>A80tldOV78k7=c;*;7<z<?6b!>XCH0`rmpRh&7irG%FFJ$MN1P>JlPRH9TLXxj@&|2amM4nIMF7(rXkV3xL-"
    "+i3D;M#B`ok;71vRVLDN<gpn_Gk;3fae&8`Or8~}0GS*5W1Zd4+~Tmr8Q~!D2(((iY2p|4>V}e_V{MiBxqiZg&1-$mFl9;y?60S3"
    "nIVThWb6n`yTgP;cm~6Zsx(>A2{NG$6vA1HV@-BN+6Y2_qM?TX&rTlRm`-mCnr0{V%XlDe98gW?LQj*c(;x|v>0``^T#*E@UPusR"
    "2wKn&qy)8xFK0s?dO7LcH8STwPyTM)WXX8FhHa4F?4qi8S4mzTij{s0(MrENprC2zxWez8n_~<VEuU<bbcP-8o{$<BA=>I2yi3Vs"
    "6#*eNa7@<Oiru$Hs^2;|o!Vo9Gf~o1B~wvd?OR!`qN+idm5qtjo9tr*%-F`L7h-z`5E=n*)L6cxfZoz;dMxzOT%dlUM^Z3l>U=(o"
    "Y;jTCb8^JqeWS@vUoYNcc2*J#>csV-#uj8lAVjjHD(5p%IK0t};-)0-<SSkslm*@*58m|^#VhR+L`QWfy{8YQEKssMX!5-!rN=Ux"
    "0AxdDPP8X9^a+f723`6$q!5!j#6GZ?P_P3C?rf8XP}>wxgJvkD8+}N|9h%}|DnH>_={ZT(l5IiU6uLHYMN<l58D~SM4;Fwn$#{Gl"
    "Va(_P4(<p#d0XK&T@~A3row4|Hc84QXR8EPWY`cEnLNB}@!vqcJ|ci#d{Z!@b8gatK}CkXAaiOXS`|bmwS7lFJbOdK^myN{l70m2"
    "tIc-spZL|>eDyvdQ9;${BMy3(Z&lPV9k<A$egyF0@afx^uw+KV3%dTp^NUYlhN(&%T-X9uCDqFTt7H;o3n@|psg~iQl);=-Ehs-H"
    "5sk|ysuso;X+bQjr=m;)S*HS3lDw!#rzu(Y7qycoVr;ULZ;~!KO_Ce}>IzumBjw;=v02J0v^*PpIvQWP2@FJnaVaUoU?i(+x|BJP"
    "WaW_uhBUv^ad)#&U&qGzLUo<|`o$D+XVQT?(Z!|ggu?$j(LIoohR)oZ(r75}e@@#CrQ3McaG0_NTD)CVGI;vmOx1y_K!@bc(g}J|"
    "kF1u%M6c1Kt8@5fHHjUm(GWd&v-j%h-r*j3zmN_uPHQc{RV9ejRpFFIQlDh!Pw9pxODXBK$r4wi+8Y_oq~WU$0%+7=d4bxRNZx>X"
    "xU`}(ovIQr8RUkz%_D6$ud&@6ZavaoZc6>MqNu$HO|7N%sY~iN=R#RGzg4ekA2jmSnDZ~A!fdCH)OEHJL>MAXQlhalU18F_;xVG^"
    "oqCq^VUp?t&yVQC+ImfC0rXT6qo6IQLq|~lTiIga{uU)?eCbs>fXR13d{I@WAb`{;IxJC;1m$9hL9@Vm#tNySI;?2y^jtMIIpGxQ"
    "OLIUzjAfz|y5k~q0L7ud9jFVxH<@LP#qYH7?Sho@(wB+((M1(%XQ!f9Fde6&A@OVedQ1(UI9d=AmBv!A^L5MO^i5|q*)Z53-|9IQ"
    "Uw~<}l&Ib23be0{bGHCak7PWip{Qbhv4(IwzFoCPSj{<ZTWTlir*ReuvvZmF4(iBMmBg3jS2Ety*QfMVB(^lZO4l{{S)TqA{V~mr"
    "M#A+1+Wir1ry;49e<`9(baWQcu6~Ao-u;0#J8b?&h%1S-ma1OvXh*mr;7lyJ#4Ybk8as`MEkAFQQgK#^jr+_r$@vx-wQJr9kgB9W"
    "*^yX&Rd~8nmyKf=OC>TgC|g8=++3uOG>3t8Z}?0$Q#&##6)9SsEd{i{m4!E?cvdb8DR_yQq-hE+U(j$l>hn$arSv4?R#s97>XVZ}"
    "1#;3hOW7G)R7*=xr5s<0Bnr-Umq-I-=PvdUO`Ig~oH9*bE`)lyloQ4!&%~)9DAQz|+y7i&k96k~X;Kz1vl}!0Y&xdX#|_Br94Wtr"
    "Pg~h=nj}-MC1__5WIM%f7Q3ZMr!-=Grfgo^Y2neZB1=-=gHAK$G*Omr+1x6dL8K41ctH+Dd{3(wUqP4U(M);tZ4v{sQJ|R<-&cVk"
    ")u{Ia`S~BgGu1ft3SR(Hu3)yH3dijl>?Yrd`h$>93BqpQ!5@-}2@YMXMw4=il>zCw>g>w<A)~&$YLX8DCBvtNaCT0YND&)1l|T3L"
    "x<~y3Bj%eOid;{uV?_!(nF&ECnx2gm;Dv-FCf<ya@^jalcI(-q0II<l&N@ak6>t*3K<RjY`IQVY$W6{TrPN$Za=f)n{H9w@4U#1y"
    "E@EttaJ)4ROPQf^FU44wqO`w`%q#>=qyFvqNiT+5Jcojg9=ZDH8>W|gifVsxe|H^pZd`?O+`QLAS4kA&keUvA<oDs24+8!8=kI<="
    "nNPAL6Lm>NBvJWSBg#?I;4*zTZ*6s+%$ze3B21QdT<=|7qVN4L*l&B1IbhG6WuZJU_8!s^7?OE`wm^23z<n1WQU|oo7dC|N4)>pq"
    "=o(=1c}qEtSw}&ra!zFc&J+Cfj&t1l%QDWP;hzvfD55Dpe!zkpEO5f3r3f|Gxwsezkw3D4xH2Bk9`#Ft3#w!gp{pb^l#e@6IcKi7"
    "a{Qlv9>dCve_q`<t!m|D<qY}!-Ij2@sJ3CRyzJ5qGSpK6S9gvA9xPA4fP2St<MB^<<t*t;!uYMYe@0RRbslCB$oom>#mI0<ptvGQ"
    "x27`33QpKe69<K2=54q{?)i)!bwwbipLAM)RIiPlLy%f%a}}Bf&C@BoliVvdv-<}rh<Mp`&DE1oD}C!$>8t=9{{y}sH51a|?oy{<"
    "(;mU=1VMU;@o_E6k;HC<U&sg<7K%NafTzXFf)H6&s<s<tkTZ5TuBMl*AU2K@A!Y*SPm2}m&{%PuE2+A|xQC>8h;c-E3chXgm(*lW"
    "Ch6&(OyE?3=oKj6A<^NA*EqOjv_J~aplH;a5wqfLk5p<Qb)V28BnkL=lfX``Bt&HT?55>~1VbwBmC&PW7~8t?_Ptd?G!xYn5$$fu"
    "t<=v%Ol4e0H}f4h<vL7!IEl=u8%Fk{MVsf$F<t8AiAzS=nl8?>D!tkiUuD>VS^~4g6JHh(UiQg%ayjSE3cheJH^I}b+<a?@1fk<W"
    "?PBV+grsH-N7nPvhnJ&H(D$_bkbKNBZqs$r<frDFVxv__tmYqh5ch<ak&x7L<s_4S6gr!d2N3F-d59IF6r-l;e4D{7%T?A_1F^y>"
    "L8GmigIK!lNuaA)h}4@~L{)!*mF<+hUS_-#k^MCxa2c6H@^;o+Ahb{`Sg3FTp!I$j60>}L3R(x7^2}wk*r%8VG7{Cibnqvw&4jIC"
    "%i?>5fk$t#dD4<#<la?O+v=S*K$yw{0<tE6AS7Bw0V8l&WXD?(x8dM|oKgw!S}nTbrqv=9q1$Rvri)g~6*ujO>)lHK7b>tZtN"
)


def baslik(metin):
    print()
    print("=" * 60)
    print("  " + metin)
    print("=" * 60)


def adim(n, toplam, metin):
    print(f"\n[{n}/{toplam}] {metin}")


def calistir(komut, **kw):
    sonuc = subprocess.run(komut, capture_output=True, text=True, encoding="utf-8", errors="replace", **kw)
    if sonuc.returncode != 0:
        print(sonuc.stdout[-3000:])
        print(sonuc.stderr[-3000:])
        raise RuntimeError(f"Komut basarisiz oldu: {' '.join(map(str, komut[:3]))} ...")
    return sonuc


def kaynak_kodu():
    return zlib.decompress(base64.b85decode(KAYNAK)).decode("utf-8")


# ------------------------------------------------------------------ calisan kopyayi durdur

def surec_adi(pid):
    s = subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/FO", "CSV", "/NH"], capture_output=True, text=True,
                       errors="replace")
    satir = s.stdout.strip().splitlines()
    return satir[0].split('","')[0].strip('"').lower() if satir and satir[0].startswith('"') else ""


def calisani_durdur():
    pid = None
    try:
        with open(OTURUM_DOSYA, encoding="utf-8") as f:
            oturum = json.load(f)
        pid = int(oturum.get("pid", 0))
        u = urllib.parse.urlparse(oturum["url"])
        token = urllib.parse.parse_qs(u.query)["t"][0]
        istek = urllib.request.Request(f"{u.scheme}://{u.netloc}/api/cikis", data=b"{}", method="POST",
                                       headers={"X-Token": token, "Content-Type": "application/json"})
        urllib.request.urlopen(istek, timeout=3).read()
        print("    Calisan uygulama kapatiliyor (fan guvenli hiza aliniyor)...")
        for _ in range(24):
            time.sleep(0.5)
            if not surec_adi(pid):
                break
    except Exception:
        pass
    # eski surumler (python ile calisan) ya da yanit vermeyen kopya
    if pid and surec_adi(pid) in ("python.exe", "pythonw.exe", "py.exe", "pyw.exe", "corexv2fan.exe"):
        subprocess.run(["taskkill", "/PID", str(pid), "/F"], capture_output=True)
        time.sleep(1)
    subprocess.run(["taskkill", "/IM", UYGULAMA + ".exe", "/F"], capture_output=True)
    time.sleep(0.5)


# ------------------------------------------------------------------ kisayol ve kayit

def kisayol_olustur(hedef_yol_ifadesi, exe, aciklama):
    exe = exe.replace("'", "''")
    ps = (
        f"$yol = {hedef_yol_ifadesi}; "
        "$k = (New-Object -ComObject WScript.Shell).CreateShortcut($yol); "
        f"$k.TargetPath = '{exe}'; $k.WorkingDirectory = '{os.path.dirname(exe)}'; "
        f"$k.IconLocation = '{exe},0'; $k.Description = '{aciklama}'; $k.Save()"
    )
    calistir(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", ps], creationflags=PENCERESIZ)


def kayit_ekle(boyut_kb):
    import winreg

    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, KALDIR_ANAHTAR) as k:
        for ad, deger in (
            ("DisplayName", GORUNEN_AD),
            ("DisplayVersion", VERSIYON),
            ("Publisher", "Kendi yapimin"),
            ("DisplayIcon", f'"{EXE}",0'),
            ("InstallLocation", KURULUM_DIZIN),
            ("UninstallString", f'"{EXE}" --kaldir'),
        ):
            winreg.SetValueEx(k, ad, 0, winreg.REG_SZ, deger)
        winreg.SetValueEx(k, "EstimatedSize", 0, winreg.REG_DWORD, int(boyut_kb))
        winreg.SetValueEx(k, "NoModify", 0, winreg.REG_DWORD, 1)
        winreg.SetValueEx(k, "NoRepair", 0, winreg.REG_DWORD, 1)


# ------------------------------------------------------------------ simge

SIMGE_BETIGI = r"""
import sys
from PIL import Image, ImageDraw
boyut = 256
img = Image.new("RGBA", (boyut, boyut), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rounded_rectangle((8, 8, 248, 248), radius=56, fill=(14, 16, 17, 255))
yesil = (126, 227, 90, 255)
d.ellipse((40, 40, 216, 216), outline=yesil, width=18)
for a in range(3):
    d.pieslice((72, 72, 184, 184), start=a * 120 - 20, end=a * 120 + 40, fill=yesil)
d.ellipse((110, 110, 146, 146), fill=(14, 16, 17, 255))
img.save(sys.argv[1], sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
"""


# ------------------------------------------------------------------ kurulum

def kur():
    baslik(f"{GORUNEN_AD} {VERSIYON} - kurulum")
    print("Bu islem uygulamayi CoreXV2Fan.exe olarak derleyip bilgisayarina kurar.")
    print("Internet baglantisi gerekir, ilk seferde 2-5 dakika surebilir.")
    print(f"Kurulum yeri: {KURULUM_DIZIN}")
    toplam = 6

    adim(1, toplam, "Calisan uygulama varsa kapatiliyor")
    calisani_durdur()

    gecici = tempfile.mkdtemp(prefix="corexv2fan_")
    try:
        adim(2, toplam, "Derleme ortami hazirlaniyor (sanal ortam)")
        venv = os.path.join(gecici, "venv")
        calistir([sys.executable, "-m", "venv", venv])
        vpy = os.path.join(venv, "Scripts", "python.exe")
        calistir([vpy, "-m", "pip", "install", "--upgrade", "--disable-pip-version-check", "pip"])

        adim(3, toplam, "Gerekli paketler indiriliyor: " + ", ".join(p.split(">")[0] for p in PAKETLER))
        calistir([vpy, "-m", "pip", "install", "--disable-pip-version-check", *PAKETLER])

        adim(4, toplam, "Uygulama derleniyor (CoreXV2Fan.exe)")
        kaynak = os.path.join(gecici, "CoreXV2Fan.py")
        with open(kaynak, "w", encoding="utf-8") as f:
            f.write(kaynak_kodu())
        simge = os.path.join(gecici, "simge.ico")
        betik = os.path.join(gecici, "simge_yap.py")
        with open(betik, "w", encoding="utf-8") as f:
            f.write(SIMGE_BETIGI)
        calistir([vpy, betik, simge])
        calistir([vpy, "-m", "PyInstaller", "--noconfirm", "--clean", "--onefile", "--windowed",
                  "--name", UYGULAMA, "--icon", simge, "--hidden-import", "pystray._win32",
                  "--distpath", os.path.join(gecici, "dist"), "--workpath", os.path.join(gecici, "work"),
                  "--specpath", gecici, kaynak], cwd=gecici)
        derlenen = os.path.join(gecici, "dist", UYGULAMA + ".exe")
        if not os.path.exists(derlenen):
            raise RuntimeError("Derleme tamamlandi ama exe bulunamadi")

        adim(5, toplam, "Kuruluyor")
        os.makedirs(KURULUM_DIZIN, exist_ok=True)
        for deneme in range(10):
            try:
                shutil.copy2(derlenen, EXE)
                break
            except PermissionError:
                time.sleep(1)
        else:
            raise RuntimeError("Eski CoreXV2Fan.exe kullanimda, uzerine yazilamadi. Bilgisayari yeniden baslatip tekrar dene.")
        kisayol_olustur("[Environment]::GetFolderPath('Desktop') + '\\Core X V2 Fan.lnk'", EXE, GORUNEN_AD)
        kisayol_olustur("[Environment]::GetFolderPath('Programs') + '\\Core X V2 Fan.lnk'", EXE, GORUNEN_AD)
        kayit_ekle(os.path.getsize(EXE) // 1024)
        print("    Masaustu ve Baslat menusu kisayollari eklendi.")
        print("    'Yuklu uygulamalar' listesine eklendi (oradan kaldirilabilir).")
    finally:
        shutil.rmtree(gecici, ignore_errors=True)

    adim(6, toplam, "Uygulama baslatiliyor")
    subprocess.Popen([EXE], cwd=KURULUM_DIZIN, creationflags=0x00000008)  # DETACHED_PROCESS

    baslik("Kurulum tamamlandi")
    print("Core X V2 Fan saatin yanindaki tepside calisiyor; penceresi birazdan acilir.")
    print()
    print("Hatirlatmalar:")
    print(" - Razer Synapse kapali olmali (acilista baslamasini da kapat), yoksa fan ayarini ezer.")
    print(" - GPU sicakligi icin LibreHardwareMonitor yonetici olarak acik ve")
    print("   Options > Remote Web Server > Run secili olmali.")
    print(" - Windows acilisinda baslamasi icin pencerede kutuyu isaretle.")
    print(" - Bu kurulum dosyasina artik gerek yok; guncellemek icin yenisini calistirman yeterli.")


def kaldir():
    if os.path.exists(EXE):
        subprocess.Popen([EXE, "--kaldir"], cwd=os.path.dirname(EXE))
        print("Kaldirma penceresi acildi.")
    else:
        print("Uygulama kurulu gorunmuyor.")


def main():
    if os.name != "nt":
        print("Bu kurulum sadece Windows icindir.")
        return
    if sys.version_info < (3, 10):
        print(f"Python {sys.version.split()[0]} cok eski. python.org'dan guncel Python kur.")
        return
    if "--kaldir" in sys.argv:
        return kaldir()
    if os.path.exists(EXE):
        baslik(f"{GORUNEN_AD} zaten kurulu")
        print("1) Guncelle / yeniden kur")
        print("2) Kaldir")
        print("3) Cik")
        secim = input("\nSecimin (1/2/3): ").strip()
        if secim == "2":
            return kaldir()
        if secim != "1":
            return
    else:
        input("\nKurulumu baslatmak icin Enter'a bas (vazgecmek icin pencereyi kapat)...")
    kur()


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        print("\nIptal edildi.")
    except Exception as e:
        print(f"\nHATA: {e}")
        print("Sorun bildirirken bu pencerenin ekran goruntusunu ekleyebilirsin.")
    input("\nKapatmak icin Enter'a bas...")
