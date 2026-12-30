//! Paramètres (repris de la v3.9.0 PowerShell). Fichier : %APPDATA%\JW-Video-Downloader\reglages.json
//! Les clés gardent les mêmes noms que la v3 pour relire ses réglages.
use crate::sound::Format;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "PascalCase")]
pub struct Settings {
    pub dossier: String,
    pub qualite: String,
    pub sous_titres: bool,
    pub sous_dossier: bool,
    pub sous_titres_fichier: bool,
    pub audiodescription: bool,
    pub format_sous_titres: String,
    pub langue: String,
    pub export_dossier: String,
    pub export_groupe: bool,
    pub export_format: String,
    pub ouvrir_export: bool,
    pub pdf_titre: bool,
    pub pdf_titre_texte: String,
    pub pdf_date: bool,
    pub pdf_racine: bool,
    pub pdf_resume: bool,
    pub pdf_sommaire: bool,
    pub simultanes: u32,
    pub limite_vitesse: bool,
    pub vitesse_max: f64,
    pub nouveautes: bool,
    /// Chercher une nouvelle version de l'application au démarrage.
    pub maj: bool,
    /// demander / toujours / jamais
    pub scan_demarrage: String,
    /// racine / virgule / imbrique / categorie / modele
    pub rangement: String,
    pub modele_dossier: String,
    /// Dossier de JW Library gardé : ni renommage, ni classement par dossiers.
    pub noms_origine: bool,
    /// Règles de classement (clé -> activée). Détail repris à l'étape 4.
    pub regles: BTreeMap<String, bool>,
    /// Nom de la langue : dossier des vidéos à la racine.
    pub nom_langue: String,
    /// Éditeur des sous-titres (.exe) ; vide : le premier trouvé.
    pub editeur: String,
    /// Journal des opérations, et son format : csv / txt / html.
    pub journal: bool,
    pub journal_format: String,
    /// Dossier du journal des opérations (vide : le dossier racine) et du journal des activités (vide : les données de l'application).
    pub dossier_journal: String,
    pub dossier_activites: String,
    /// Ouvrir toute seule la fenêtre « Activité » au début d'une analyse ou d'un contrôle.
    pub activite_auto: bool,
    /// auto (comme Windows) / fr / en / es / pt / de / it / nl
    pub langue_interface: String,
    /// systeme / clair / sombre
    pub theme: String,
    /// Sous-titres automatiques (Whisper) : modèle « base » (rapide), « small » (précis) ou « turbo » (très précis).
    pub whisper_modele: String,
    /// Puissance laissée à Whisper : econome / equilibre / maximum.
    pub whisper_puissance: String,
    /// Mots à privilégier (orthographe reprise par Whisper), séparés par des virgules.
    pub whisper_mots: String,
    /// Son des vidéos : « video » (vidéo seule), « les_deux », « son » (son seul) ou « soustitres » (sous-titres seuls).
    pub son: String,
    /// Avec « Sous-titres seuls » : garder le fichier de sous-titres, et faire un document Word.
    pub st_fichier: bool,
    pub st_word: bool,
    /// « mp3 » ou « m4a ».
    pub format_son: String,
    /// Débit des MP3 : 64 (mono), 128 ou 192 kbit/s.
    pub qualite_mp3: u32,
    /// « Tout cocher » prend aussi la branche « Audio ».
    pub inclure_audio: bool,
    /// Le déplacement des vidéos vers le dossier « Vidéo » a été proposé.
    pub dossiers_vus: bool,
    /// Mise en page des transcriptions : actuel / livret / bandeau / perso.
    pub modele: String,
    /// Fichier Word de « Mon modèle ».
    pub modele_perso: String,
    /// Dernière version dont les nouveautés ont été montrées ; vide : réglages d'avant la 4.19.0.
    pub version_vue: String,
    /// Dossier racine pas encore choisi : rien n'est enregistré avant (la question revient au prochain lancement).
    #[serde(skip)]
    pub pending: bool,
    /// Le fichier des réglages existait mais n'a pas pu être lu.
    #[serde(skip)]
    pub unreadable: bool,
    /// Code -> nom, lu sur jw.org au démarrage.
    #[serde(skip)]
    pub noms_langues: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        let home = dirs::home_dir().unwrap_or_default();
        Self {
            dossier: home.join("Downloads").join("Vidéos jw.org").to_string_lossy().into_owned(),
            qualite: "720p".into(),
            sous_titres: false,
            sous_dossier: true,
            sous_titres_fichier: false,
            audiodescription: true,
            format_sous_titres: "srt".into(),
            langue: "F".into(),
            export_dossier: String::new(),
            export_groupe: true,
            export_format: "pdf".into(),
            ouvrir_export: true,
            pdf_titre: true,
            pdf_titre_texte: "Liste des fichiers jw.org".into(),
            pdf_date: true,
            pdf_racine: true,
            pdf_resume: true,
            pdf_sommaire: true,
            simultanes: 1,
            limite_vitesse: false,
            vitesse_max: 5.0,
            nouveautes: true,
            maj: true,
            scan_demarrage: "demander".into(),
            rangement: "virgule".into(),
            modele_dossier: "{Catégorie}\\{Sous-catégorie}".into(),
            noms_origine: false,
            regles: BTreeMap::new(),
            nom_langue: "Français".into(),
            theme: "systeme".into(),
            langue_interface: "auto".into(),
            editeur: String::new(),
            journal: true,
            journal_format: "csv".into(),
            dossier_journal: String::new(),
            dossier_activites: String::new(),
            activite_auto: true,
            whisper_modele: "small".into(),
            whisper_puissance: "equilibre".into(),
            whisper_mots: crate::subgen::WORDS.into(),
            son: "video".into(),
            st_fichier: true,
            st_word: true,
            format_son: "mp3".into(),
            qualite_mp3: 128,
            inclure_audio: false,
            dossiers_vus: false,
            modele: "actuel".into(),
            modele_perso: String::new(),
            version_vue: String::new(),
            noms_langues: BTreeMap::new(),
            pending: false,
            unreadable: false,
        }
    }
}

fn path() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("JW-Video-Downloader").join("reglages.json")
}

impl Settings {
    /// Sans réglages lisibles : ceux par défaut, avec `pending` (premier lancement).
    pub fn load() -> Self { Self::read(&path()) }
    fn read(file: &std::path::Path) -> Self {
        match fs::read_to_string(file) {
            Ok(t) => serde_json::from_str(t.trim_start_matches('\u{feff}'))
                .unwrap_or_else(|_| Self::first(true)),
            Err(e) => Self::first(e.kind() != std::io::ErrorKind::NotFound),
        }
    }
    /// Réglages proposés au premier lancement, sans « Quoi de neuf ». L'audiodescription n'y est pas ; elle reste dans les réglages déjà enregistrés sans cette clé.
    fn first(unreadable: bool) -> Self { Self { pending: true, unreadable, audiodescription: false, version_vue: crate::VERSION.into(), ..Self::default() } }
    /// Garde une copie des réglages illisibles avant qu'ils soient remplacés.
    pub fn keep_unreadable() { let _ = fs::copy(path(), path().with_extension("illisible.json")); }
    /// Nom du dossier d'une langue.
    pub fn lang_dir(&self, code: &str) -> String {
        let name = self.noms_langues.get(code).cloned()
            .unwrap_or_else(|| if code == self.langue { self.nom_langue.clone() } else { code.to_string() });
        let mut c = name.chars();
        let name: String = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
        crate::names::safe_name(&name, &self.regles)
    }
    pub fn subs_only(&self) -> bool { self.son == "soustitres" }
    pub fn sound_format(&self) -> Format {
        if self.format_son == "m4a" { Format::M4a } else { Format::Mp3(self.qualite_mp3) }
    }
    /// Le dossier des vidéos, ou des audios, sous celui de la langue.
    pub fn kind_dir(&self, audio: bool) -> &'static str {
        if audio { "Audio" } else if self.langue == "F" { "Vidéo" } else { "Video" }
    }
    /// Dossier de la langue choisie.
    pub fn lang_root(&self) -> PathBuf { PathBuf::from(self.dossier.trim()).join(self.lang_dir(&self.langue)) }
    pub fn save(&self) -> std::io::Result<()> {
        if self.pending { return Ok(()); }
        let p = path();
        if let Some(d) = p.parent() { fs::create_dir_all(d)?; }
        fs::write(p, serde_json::to_string_pretty(self).unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::Settings;
    #[test]
    fn first_launch() {
        let dir = std::env::temp_dir().join(format!("jw-reglages-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("reglages.json");
        let s = Settings::read(&file);
        assert!(s.pending && !s.unreadable && !s.audiodescription && !s.sous_titres_fichier && s.qualite == "720p" && s.version_vue == crate::VERSION);
        std::fs::write(&file, "\u{feff}{\"Dossier\": \"D:\\\\Videos\"}").unwrap();
        let s = Settings::read(&file);
        assert!(!s.pending && s.dossier == "D:\\Videos" && s.audiodescription && s.version_vue.is_empty());
        std::fs::write(&file, "{ abîmé").unwrap();
        let s = Settings::read(&file);
        assert!(s.pending && s.unreadable);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
