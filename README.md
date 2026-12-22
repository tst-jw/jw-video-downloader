<div align="center">

<img src="assets/logo.png" width="120" alt="Logo JW Video Downloader">

# JW Video Downloader

[![Télécharger](https://img.shields.io/badge/T%C3%A9l%C3%A9charger-derni%C3%A8re%20version-2e7d32?style=for-the-badge)](https://github.com/tst-jw/jw-video-downloader/releases/latest)
&nbsp;
![Windows 10 et 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=for-the-badge&logo=windows&logoColor=white)
&nbsp;
![Gratuit](https://img.shields.io/badge/gratuit-sans%20installation-555?style=for-the-badge)
&nbsp;
![Téléchargements](https://img.shields.io/github/downloads/tst-jw/jw-video-downloader/total?label=T%C3%A9l%C3%A9chargements&style=for-the-badge&color=1f3a5f)
&nbsp;
[![Licence MIT](https://img.shields.io/badge/licence-MIT-2e7d32?style=for-the-badge)](LICENSE)

</div>

**Toutes vos vidéos de jw.org, bien rangées et toujours à jour.**

Vous avez un dossier rempli de vidéos aux noms incompréhensibles ? L'application les reconnaît, les renomme et les range. Elle télécharge aussi celles qui vous manquent.

- 📁 **Ranger** : reconnaît les vidéos que vous avez déjà, les renomme clairement et les classe par catégorie.
- ⬇️ **Télécharger** : tout jw.org ou seulement votre sélection, dans la langue et la qualité de votre choix.
- 🔄 **Rester à jour** : signale les nouvelles vidéos et celles qui ont changé sur jw.org.
- 💬 **Sous-titrer** : récupère les sous-titres et transcrit les vidéos qui n'en ont pas, directement sur votre ordinateur.
- 🔎 **Retrouver** : cherche une vidéo par un mot de son titre.
- 🔗 **Exporter** : crée la liste des vidéos avec leurs liens.

Rien n'est renommé ni déplacé sans votre accord.


<p align="center"><img src="assets/capture-principale.png" width="820" alt="Fenêtre principale : catégories de jw.org à gauche, vidéos à droite"></p>

<p align="center">
<img src="assets/capture-activite.png" width="400" alt="Fenêtre Activité pendant une recherche de nouvelles vidéos">
&nbsp;
<img src="assets/capture-parametres.png" width="400" alt="Fenêtre Paramètres">
</p>

---

## ✨ Ce que fait l'application

| | |
|---|---|
| 📂 **Toutes les catégories de jw.org** | Parcourez le catalogue comme sur le site, dans un arbre à cases. Cochez une vidéo, une sous-catégorie ou une catégorie entière. |
| ⬇️ **Téléchargement en un clic** | Plusieurs vidéos en parallèle, qualité au choix (720p conseillée), place libre vérifiée avant de commencer. Après une coupure, le téléchargement reprend où il en était. |
| 🟢 **Vous voyez ce que vous avez déjà** | Vert : tout est téléchargé. Orange : une partie. Rouge : rien encore. Un clic sur le titre d'une vidéo présente l'ouvre. |
| 🗂️ **Rangement et noms propres** | Un dossier par langue, des sous-dossiers par catégorie, des noms de fichiers lisibles. Les règles se règlent avec un aperçu. |
| 🔍 **Analyse de votre dossier** | L'application reconnaît les vidéos déjà présentes, même renommées, et propose de les renommer, les déplacer ou mettre les doublons de côté. Les vidéos mises à part (remplacées, retirées, doublons, non reconnues, hors catalogue) sont aussi vérifiées et renommées, et celles publiées hors des catégories vont dans « _Hors catalogue ». |
| 🛡️ **Contrôle de vos fichiers** | Repère les vidéos abîmées, mises à jour (avec la date de mise à jour) ou retirées de jw.org. |
| 💬 **Sous-titres** | En fichier séparé .srt ou .vtt, avec le même nom que la vidéo. Conversion en document Word ou PDF. |
| 🎙️ **Sous-titres automatiques** | Pour une vidéo sans sous-titres, ou n'importe quel fichier de votre disque (Outils › Transcription d'une vidéo…) : [Whisper](https://github.com/openai/whisper) (OpenAI, via [whisper.cpp](https://github.com/ggml-org/whisper.cpp)) tourne sur votre PC, rien n'est envoyé sur internet. Trois modèles au choix, et une puissance réglable pour les petits PC. |
| 🆕 **Nouvelles vidéos** | Affiche les vidéos parues ou mises à jour sur le dernier jour, 7, 15 ou 30 jours. |
| 🔗 **Liens et recherche** | Collez un lien jw.org (vidéo, catégorie, article) ou cherchez dans tout le catalogue. |
| 📄 **Exports PDF et Excel** | Une liste de vos vidéos, dans l'ordre de jw.org. |

## 🛟 Rien ne se fait sans vous

- **Aucun fichier n'est supprimé** par l'analyse ou le contrôle : les vidéos sont mises de côté dans des dossiers comme « _Doublons » ou « _Retirées de jw.org ».
- **Seules les lignes que vous cochez** sont appliquées.
- Les fichiers déjà présents ne changent de nom ou de place qu'après votre validation.

## 🚀 Démarrer en 3 étapes

1. **Téléchargez** `jw-video-downloader_X.Y.Z.exe` (X.Y.Z = numéro de version) depuis la [dernière version](https://github.com/tst-jw/jw-video-downloader/releases/latest). Pas d'installation : il suffit de le lancer.
2. **Choisissez votre dossier** : l'application le demande au premier lancement et le garde aux versions suivantes. La qualité se règle dans « Paramètres > Téléchargement ».
3. **Cochez et téléchargez** : cliquez sur une catégorie à gauche, cochez les vidéos, puis « Télécharger la sélection ».

L'application vous prévient quand une nouvelle version est disponible et se met à jour toute seule.
Le Guide complet s'ouvre avec la touche **F1** ou **Aide › Guide** (texte dans [GUIDE.md](GUIDE.md)).

## 🎨 Confort

- Apparence claire, sombre ou comme Windows.
- Interface en français, anglais, espagnol, portugais, allemand, italien et néerlandais.
- Vidéos dans toutes les langues proposées par jw.org.
- Une petite icône sur chaque bouton, menus compacts.
- Un seul journal (CSV, TXT ou HTML) : vous choisissez son dossier, vous le convertissez d'un format à l'autre et vous pouvez le supprimer depuis Paramètres › Journal.
- Filtre et recherche avec l'astérisque (« traduc* »), et touche Échap pour fermer les fenêtres.
- Colonnes triables et redimensionnables, clic droit pour copier ou envoyer un lien (y compris JW Library).
- « Vider le cache » (Paramètres > Téléchargement) : la taille et le dossier de chaque élément sont affichés avant d'effacer.

## ❓ Questions fréquentes

<details>
<summary><b>Windows Defender bloque le programme</b></summary>

C'est fréquent pour un programme récent et non signé. Ouvrez « Sécurité Windows > Protection contre les virus et menaces > Historique de protection » pour l'autoriser. Le code source est entièrement visible dans ce dépôt.
</details>

<details>
<summary><b>Le téléchargement s'est arrêté</b></summary>

Relancez le même téléchargement : il reprend là où il s'était arrêté.
</details>

<details>
<summary><b>Où voir ce qui s'est passé ?</b></summary>

« Aide > Afficher le journal » liste les téléchargements et les erreurs. Leur emplacement se choisit dans « Paramètres > Journal ».
</details>

## 🛡️ Windows affiche un avertissement ?

L'application n'est pas signée numériquement (une signature coûte cher pour un projet gratuit). Au premier lancement, Windows peut afficher « Windows a protégé votre ordinateur » (SmartScreen), et Defender peut parfois signaler à tort un programme récent. Ce n'est pas un virus : le code est ouvert et chacun peut le lire ici.

- **SmartScreen** : cliquez sur **Informations complémentaires**, puis sur **Exécuter quand même**.
- **Defender** : ouvrez **Sécurité Windows › Protection contre les virus et menaces › Historique de protection**, puis autorisez l'application.
- Téléchargez toujours l'exécutable depuis la page [Releases](https://github.com/tst-jw/jw-video-downloader/releases/latest) de ce dépôt, et nulle part ailleurs.

## ⚖️ Conditions d'utilisation de jw.org

Ce type de logiciel est permis par jw.org. Ses [conditions d'utilisation](https://www.jw.org/fr/conditions-d-utilisation/) autorisent de regarder et de télécharger les vidéos et les publications pour un usage personnel et non commercial, et précisent que cela « n'interdit pas la diffusion d'applications gratuites et non commerciales conçues pour télécharger des fichiers électroniques depuis la partie publique du site, par exemple des fichiers EPUB, PDF, MP3 et MP4 ».

En pratique : cette application est gratuite, sans but commercial, et ne contient aucun contenu de jw.org ; elle télécharge seulement les fichiers publics, depuis les liens officiels. De votre côté, gardez les fichiers pour votre usage personnel : n'en publiez pas sur un autre site, un réseau social ou une autre application, et ne les utilisez pas à des fins commerciales. Lisez les conditions complètes pour être sûr.

## 📬 Contact

Un bug, une idée ? Utilisez « Aide > Signaler un bug ou proposer une amélioration… » dans l'application, ou ouvrez une [issue](https://github.com/tst-jw/jw-video-downloader/issues).

Nouveautés de chaque version : [CHANGELOG.md](CHANGELOG.md).

---

<div align="center">
<sub>
Projet personnel, gratuit et non officiel, réalisé par <b>tst</b>.<br>
Il n'est ni affilié à jw.org ni approuvé par ses éditeurs. Les vidéos restent la propriété de leurs auteurs : respectez les conditions d'utilisation de jw.org.<br>
Écrit en Rust. Code sous <a href="LICENSE">licence MIT</a>.
</sub>
</div>
