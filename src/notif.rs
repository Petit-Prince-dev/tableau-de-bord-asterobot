//! Les notifications du système pour les MP.
//!
//! Sur le PC : une notification Windows (toast) par MP reçu fenêtre en arrière-plan, sous le nom et le logo du
//! tableau de bord, enregistrés une fois dans le registre de l'utilisateur (HKCU\Software\Classes\AppUserModelId).
//! Sur Android : c'est le service Java de veille (android/java) qui notifie, appli ouverte ou non ; ici, je le lance
//! et je demande la permission d'envoyer des notifications.

use crate::mp::Mp;

/// Le titre et le texte de la notification d'un MP.
fn contenu(m: &Mp) -> (String, String) {
    let titre = if m.staff {
        format!("Modérateur : {}", m.avec)
    } else {
        format!("MP de {}", m.avec)
    };
    (titre, m.texte.clone())
}

/// Notifie des MP reçus : un par un jusqu'à 3, au-delà un seul résumé.
#[cfg(windows)]
pub fn mps(nouveaux: &[Mp]) {
    let (titre, texte) = match nouveaux {
        [] => return,
        [_] | [_, _] | [_, _, _] => {
            for m in nouveaux {
                let (t, x) = contenu(m);
                toast(&t, &x);
            }
            return;
        }
        _ => {
            let mut qui: Vec<&str> = nouveaux.iter().map(|m| m.avec.as_str()).collect();
            qui.dedup();
            (
                format!("{} nouveaux MP", nouveaux.len()),
                format!("De {}", qui.join(", ")),
            )
        }
    };
    toast(&titre, &texte);
}

#[cfg(not(windows))]
pub fn mps(_nouveaux: &[Mp]) {
    let _ = contenu;
}

#[cfg(windows)]
const AUMID: &str = "Asterobot.TableauDeBord.Public";

#[cfg(windows)]
fn toast(titre: &str, texte: &str) {
    use tauri_winrt_notification::{Sound, Toast};
    static ENREGISTRE: std::sync::Once = std::sync::Once::new();
    ENREGISTRE.call_once(enregistrer);
    let _ = Toast::new(AUMID)
        .title(titre)
        .text1(texte)
        .sound(Some(Sound::IM))
        .show();
}

/// Windows affiche une notification sous le nom et l'icône enregistrés pour son identifiant d'application.
#[cfg(windows)]
fn enregistrer() {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    let large = |s: &str| {
        s.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    // L'icône : le logo, copié à côté des données locales de l'utilisateur.
    let icone = std::env::var_os("LOCALAPPDATA").map(|d| {
        std::path::PathBuf::from(d)
            .join("Tableau de bord Asterobot Public")
            .join("logo.png")
    });
    if let Some(chemin) = &icone {
        if let Some(dossier) = chemin.parent() {
            let _ = std::fs::create_dir_all(dossier);
        }
        let _ = std::fs::write(chemin, include_bytes!("../icone/logo.png"));
    }
    let cle = large(&format!("Software\\Classes\\AppUserModelId\\{AUMID}"));
    let mut h: HKEY = std::ptr::null_mut();
    // SAFETY : chaînes UTF-16 terminées par un zéro, qui vivent pendant les appels ; h n'est utilisé qu'ouvert.
    unsafe {
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            cle.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut h,
            std::ptr::null_mut(),
        ) != 0
        {
            return;
        }
        let mut valeurs = vec![("DisplayName", "Tableau de bord Asterobot".to_string())];
        if let Some(chemin) = &icone {
            valeurs.push(("IconUri", chemin.to_string_lossy().into_owned()));
        }
        for (nom, valeur) in valeurs {
            let n = large(nom);
            let v = large(&valeur);
            RegSetValueExW(
                h,
                n.as_ptr(),
                0,
                REG_SZ,
                v.as_ptr().cast(),
                (v.len() * 2) as u32,
            );
        }
        RegCloseKey(h);
    }
}

/// Lance (ou relance avec d'autres réglages) le service de veille des MP, et demande la permission de notifier
/// la première fois.
#[cfg(target_os = "android")]
pub fn veille(app: &winit::platform::android::activity::AndroidApp, url: &str, bot: &str) {
    use jni::objects::{JObject, JValue};
    let Ok(vm) = (unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }) else {
        return;
    };
    let Ok(mut env) = vm.attach_current_thread() else {
        return;
    };
    // SAFETY : l'activité est une référence globale tenue par android-activity tant que l'appli vit.
    let activite = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let mut faire = || -> jni::errors::Result<()> {
        // Android 13 et plus : une notification demande la permission de l'utilisateur.
        let sdk = env
            .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
            .i()?;
        if sdk >= 33 {
            let permission = env.new_string("android.permission.POST_NOTIFICATIONS")?;
            let accordee = env
                .call_method(
                    &activite,
                    "checkSelfPermission",
                    "(Ljava/lang/String;)I",
                    &[JValue::Object(&permission)],
                )?
                .i()?;
            if accordee != 0 {
                let liste = env.new_object_array(1, "java/lang/String", &permission)?;
                env.call_method(
                    &activite,
                    "requestPermissions",
                    "([Ljava/lang/String;I)V",
                    &[JValue::Object(&liste), JValue::Int(1)],
                )?;
            }
        }
        let paquet = env
            .call_method(&activite, "getPackageName", "()Ljava/lang/String;", &[])?
            .l()?;
        let classe = env.new_string("fr.tableaudebord.publicapp.Veille")?;
        let intention = env.new_object("android/content/Intent", "()V", &[])?;
        env.call_method(
            &intention,
            "setClassName",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&paquet), JValue::Object(&classe)],
        )?;
        for (cle, valeur) in [("url", url), ("bot", bot)] {
            let c = env.new_string(cle)?;
            let v = env.new_string(valeur.trim())?;
            env.call_method(
                &intention,
                "putExtra",
                "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
                &[JValue::Object(&c), JValue::Object(&v)],
            )?;
        }
        env.call_method(
            &activite,
            "startForegroundService",
            "(Landroid/content/Intent;)Landroid/content/ComponentName;",
            &[JValue::Object(&intention)],
        )?;
        Ok(())
    };
    let _ = faire();
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
}
