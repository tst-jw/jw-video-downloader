//! Paramètres (repris de la v3.9.0 PowerShell). Fichier : %APPDATA%\JW-Video-Downloader\reglages.json
//! Les clés gardent les mêmes noms que la v3 pour relire ses réglages.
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
    /// demander / toujours / jamais
    pub scan_demarrage: String,
    /// racine / virgule / imbrique / categorie / modele
    pub rangement: String,
    pub modele_dossier: String,
    /// Règles de classement (clé -> activée). Détail repris à l'étape 4.
    pub regles: BTreeMap<String, bool>,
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
            pdf_titre_texte: "Liste des vidéos jw.org".into(),
            pdf_date: true,
            pdf_racine: true,
            pdf_resume: true,
            pdf_sommaire: true,
            simultanes: 1,
            limite_vitesse: false,
            vitesse_max: 5.0,
            nouveautes: true,
            scan_demarrage: "demander".into(),
            rangement: "virgule".into(),
            modele_dossier: "{Catégorie}\\{Sous-catégorie}".into(),
            regles: BTreeMap::new(),
        }
    }
}

fn path() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("JW-Video-Downloader").join("reglages.json")
}

impl Settings {
    pub fn load() -> Self {
        fs::read_to_string(path())
            .ok()
            .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) -> std::io::Result<()> {
        let p = path();
        if let Some(d) = p.parent() { fs::create_dir_all(d)?; }
        fs::write(p, serde_json::to_string_pretty(self).unwrap())
    }
}
