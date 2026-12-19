// SPDX-License-Identifier: GPL-3.0-or-later
//! Yeni sürümü bulma, indirme ve kurma. Her kurulum biçimi kendi dosyasıyla güncellenir.
use crate::{app::write_safely, platform::download};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://github.com/Vanti-png/FatihX/releases";
const MAX: usize = 100 << 20;

/// Programın bu bilgisayara nasıl konduğu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
// Her işletim sisteminde yalnızca bir kısmı kullanılır.
#[allow(dead_code)]
pub enum Form { Installer, Portable, Old32, Deb, Binary }
impl Form {
    /// Yayındaki dosyanın adında sürümden önce ve sonra gelenler.
    fn name(self) -> (&'static str, &'static str) {
        match self {
            Form::Installer => ("FatihX-Kurulum-", ".exe"), Form::Portable => ("FatihX-Portable-", ".exe"), Form::Old32 => ("FatihX-EskiBilgisayar-32bit-", ".exe"),
            Form::Deb => ("fatihx_", "_amd64.deb"), Form::Binary => ("fatihx-", "-linux-x86_64"),
        }
    }
    #[cfg(windows)]
    fn of(exe: &Path) -> Option<Form> {
        if cfg!(target_pointer_width = "32") { return Some(Form::Old32); }
        if !cfg!(target_arch = "x86_64") { return None; }
        Some(if exe.with_file_name("unins000.exe").exists() { Form::Installer } else { Form::Portable })
    }
    #[cfg(not(windows))]
    fn of(exe: &Path) -> Option<Form> {
        if !cfg!(target_arch = "x86_64") { return None; }
        Some(if exe == Path::new("/usr/bin/fatihx") && Path::new("/var/lib/dpkg/info/fatihx.list").exists() { Form::Deb } else { Form::Binary })
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Release { pub version: String, form: Form, sha256: String }
/// Program kapandıktan sonra başlatılacak olan: yeni sürüm ya da kurulumu.
#[derive(Clone, PartialEq, Debug)]
pub struct Launch { pub program: PathBuf, pub args: Vec<String> }
impl Launch {
    pub fn start(self) { let _ = std::process::Command::new(self.program).args(self.args).spawn(); }
}
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Update {
    #[default] Unknown,
    Checking, Current, Ready(Release), Loading(Release),
    /// İndirildi; yeniden başlatılınca yeni sürüm açılır.
    Done(Launch),
    Failed(String),
}

fn numbers(v: &str) -> Option<[u32; 3]> {
    let mut p = v.split('.').map(|n| n.parse().ok().filter(|_| n.bytes().all(|b| b.is_ascii_digit())));
    let all = [p.next()??, p.next()??, p.next()??];
    p.next().is_none().then_some(all)
}
/// Özet listesinden bu kurulum biçiminin dosyasını bulur; `now` sürümünden yeni değilse None.
fn newer(sums: &str, form: Form, now: &str) -> Result<Option<Release>, String> {
    let (head, tail) = form.name();
    let found = sums.lines().find_map(|l| {
        let (sum, name) = l.split_once(char::is_whitespace)?;
        let version = name.trim().trim_start_matches('*').strip_prefix(head)?.strip_suffix(tail)?;
        (sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit())).then_some(())?;
        Some((numbers(version)?, Release { version: version.into(), form, sha256: sum.to_ascii_lowercase() }))
    });
    let (version, release) = found.ok_or("Sürüm bilgisi okunamadı.")?;
    Ok((Some(version) > numbers(now)).then_some(release))
}
fn exe() -> Result<PathBuf, String> { std::env::current_exe().map_err(|e| format!("Programın yeri bulunamadı: {e}")) }
pub fn check() -> Result<Option<Release>, String> {
    let form = Form::of(&exe()?).ok_or("Bu bilgisayar için hazır sürüm yok.")?;
    let sums = download(&format!("{RELEASES}/latest/download/SHA256SUMS.txt"), 1 << 20)?;
    newer(&String::from_utf8_lossy(&sums), form, VERSION)
}
fn file_name(r: &Release) -> String { let (head, tail) = r.form.name(); format!("{head}{}{tail}", r.version) }
fn fetch(r: &Release) -> Result<Vec<u8>, String> {
    let data = download(&format!("{RELEASES}/download/v{}/{}", r.version, file_name(r)), MAX)?;
    verify(&data, r)?;
    Ok(data)
}
/// Eksik inen veya yolda bozulan dosya çalıştırılmaz.
fn verify(data: &[u8], r: &Release) -> Result<(), String> {
    let sum: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
    if sum == r.sha256 { Ok(()) } else { Err("İnen dosya bozuk çıktı, güncelleme yapılmadı. Yeniden dene.".into()) }
}

/// Yeni sürümü indirip kurulmaya hazır eder. `dir` ayar klasörüdür.
pub fn prepare(r: &Release, dir: &Path) -> Result<Launch, String> {
    let exe = exe()?;
    let data = fetch(r)?;
    if !matches!(r.form, Form::Installer | Form::Deb) {
        replace(&exe, &data)?;
        return Ok(Launch { program: exe, args: vec![] });
    }
    let file = dir.join(FOLDER).join(file_name(r));
    std::fs::create_dir_all(dir.join(FOLDER)).and_then(|_| write_safely(&file, &data)).map_err(|e| format!("Güncelleme kaydedilemedi: {e}"))?;
    if r.form == Form::Installer {
        // Kurulum, program kapandıktan sonra sorusuz çalışır ve yeni sürümü kendisi açar.
        return Ok(Launch { program: file, args: ["/SILENT", "/SP-", "/NORESTART", "/guncelle=1"].map(String::from).to_vec() });
    }
    install_deb(&file)?;
    Ok(Launch { program: exe, args: vec![] })
}
/// Yönetici parolasını sistemin kendi penceresi sorar.
fn install_deb(file: &Path) -> Result<(), String> {
    let out = std::process::Command::new("pkexec").args(["apt-get", "install", "-y"]).arg(file).stdin(std::process::Stdio::null()).output()
        .map_err(|_| "Güncellemek için pkexec kurulu olmalı. Yeni paketi siteden indirip kurabilirsin.")?;
    match out.status.code() {
        Some(0) => Ok(()),
        Some(126 | 127) => Err("Yönetici izni verilmedi, güncelleme yapılmadı.".into()),
        _ => Err("Paket kurulamadı. Yeni paketi siteden indirip kurabilirsin.".into()),
    }
}
/// Parola penceresi sorulacaksa FatihX'in pencereleri önünü kapatmamalıdır.
pub fn asks_password(r: &Release) -> bool { r.form == Form::Deb }

const FOLDER: &str = "guncelleme";
fn beside(exe: &Path, end: &str) -> PathBuf { let mut n = exe.file_name().unwrap_or_default().to_os_string(); n.push(end); exe.with_file_name(n) }
/// Çalışan programın dosyasını yenisiyle değiştirir. Windows çalışan dosyanın silinmesine izin vermez, adının değişmesine verir.
fn replace(exe: &Path, data: &[u8]) -> Result<(), String> {
    let (new, old) = (beside(exe, ".yeni"), beside(exe, ".eski"));
    let fail = |e: std::io::Error| format!("FatihX’in bulunduğu klasöre yazılamadı: {e}");
    write_safely(&new, data).map_err(fail)?;
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755)); }
    let done = if cfg!(windows) {
        std::fs::rename(exe, &old).and_then(|_| std::fs::rename(&new, exe).inspect_err(|_| { let _ = std::fs::rename(&old, exe); }))
    } else { std::fs::rename(&new, exe) };
    if done.is_err() { let _ = std::fs::remove_file(&new); }
    done.map_err(fail)
}
/// Önceki güncellemeden kalanları siler. Eski program hâlâ kapanıyor olabilir; birkaç kez denenir.
pub fn clean(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir.join(FOLDER));
    let Some(old) = exe().ok().map(|e| beside(&e, ".eski")).filter(|o| cfg!(windows) && o.exists()) else { return };
    std::thread::spawn(move || for _ in 0..20 { if std::fs::remove_file(&old).is_ok() { break; } std::thread::sleep(std::time::Duration::from_millis(500)); });
}

#[cfg(test)]
pub mod tests {
    use super::*;
    const SUM: &str = "a9defb47e2e8e397e0bef80f2acff4602ce7e038af56e481468019f924452b97";
    const FORMS: [Form; 5] = [Form::Installer, Form::Portable, Form::Old32, Form::Deb, Form::Binary];
    pub fn release(version: &str) -> Release { Release { version: version.into(), form: Form::Portable, sha256: SUM.into() } }
    fn sums(v: &str) -> String { FORMS.map(|f| format!("{SUM}  {}{v}{}\n", f.name().0, f.name().1)).concat() + SUM + "  LISANSLAR.html\n" }

    #[test] fn yeni_surum_taninir() {
        for f in FORMS {
            let found = newer(&sums("2.10.0"), f, "2.9.3").unwrap().unwrap();
            assert_eq!((found.version.as_str(), found.form, file_name(&found)), ("2.10.0", f, format!("{}2.10.0{}", f.name().0, f.name().1)));
            assert!(newer(&sums("2.9.3"), f, "2.9.3").unwrap().is_none() && newer(&sums("2.9.2"), f, "2.9.3").unwrap().is_none(), "eskiye dönülmez");
        }
    }
    #[test] fn bozuk_surum_listesi_reddedilir() {
        for bad in ["", "<html>", "2.1", "2.1.0.4", "../../x", "2.1.0/../../y", "+2.1.0", "2.1.-1"] {
            assert!(newer(&sums(bad), Form::Portable, "2.0.0").is_err(), "{bad}");
        }
        assert!(newer("abc  FatihX-Portable-3.0.0.exe", Form::Portable, "2.0.0").is_err(), "özetsiz dosya");
    }
    #[test] fn bozuk_dosya_kurulmaz() {
        let r = |sum: &str| Release { version: "9.0.0".into(), form: Form::Portable, sha256: sum.into() };
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verify(b"abc", &r(abc)).is_ok() && verify(b"abd", &r(abc)).is_err());
    }
    #[test] fn program_dosyasi_degisir() {
        let dir = std::env::temp_dir().join(format!("fatihx-guncelle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("FatihX-Portable-2.0.0.exe");
        for text in ["ilk", "ikinci", "üçüncü"] { replace(&exe, text.as_bytes()).or_else(|_| std::fs::write(&exe, text).map_err(|e| e.to_string())).unwrap(); assert_eq!(std::fs::read_to_string(&exe).unwrap(), text); }
        assert!(!beside(&exe, ".yeni").exists());
        assert!(replace(&dir.join("yok/a.exe"), b"x").is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
    /// İnternet ister. Son yayındaki bütün dosyalar bulunur; taşınabilir olan indirilip özeti denetlenir.
    #[test] #[ignore] fn son_surum_gercekten_iner() {
        let list = String::from_utf8(download(&format!("{RELEASES}/latest/download/SHA256SUMS.txt"), 1 << 20).unwrap()).unwrap();
        for f in FORMS { assert!(newer(&list, f, "0.0.1").unwrap().is_some(), "{f:?}"); }
        let r = newer(&list, Form::Portable, "0.0.1").unwrap().unwrap();
        assert!(fetch(&r).unwrap().starts_with(b"MZ"));
        assert!(fetch(&Release { sha256: SUM.replace('a', "b"), ..r }).is_err());
    }
}
