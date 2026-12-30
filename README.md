<div align="center">

<img src="assets/logo.png" width="120" alt="JW Video Downloader">

# JW Video Downloader

<img src="assets/drapeaux/fr.png" height="18" alt="Français" title="Français"> <b>Français</b> &nbsp;·&nbsp; <img src="assets/drapeaux/gb.png" height="18" alt="English" title="English"> <a href="README.en.md">English</a>

[![Télécharger](https://img.shields.io/badge/T%C3%A9l%C3%A9charger-derni%C3%A8re%20version-2e7d32?style=for-the-badge)](https://github.com/tst-jw/jw-video-downloader/releases/latest)
&nbsp;
![Windows 10 et 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=for-the-badge&logo=windows&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-x86__64-FCC624?style=for-the-badge&logo=linux&logoColor=black)
![macOS](https://img.shields.io/badge/macOS-Apple%20Silicon-000000?style=for-the-badge&logo=apple&logoColor=white)
&nbsp;
![Gratuit](https://img.shields.io/badge/gratuit-sans%20installation-555?style=for-the-badge)
&nbsp;
![Téléchargements](https://img.shields.io/github/downloads/tst-jw/jw-video-downloader/total?label=T%C3%A9l%C3%A9chargements&style=for-the-badge&color=1f3a5f)
&nbsp;
[![Licence MIT](https://img.shields.io/badge/licence-MIT-2e7d32?style=for-the-badge)](LICENSE)

Application disponible en<br>
<img src="assets/drapeaux/fr.png" height="20" alt="Français" title="Français"> <img src="assets/drapeaux/gb.png" height="20" alt="English" title="English"> <img src="assets/drapeaux/es.png" height="20" alt="Español" title="Español"> <img src="assets/drapeaux/br.png" height="20" alt="Português (Brasil)" title="Português (Brasil)"> <img src="assets/drapeaux/de.png" height="20" alt="Deutsch" title="Deutsch"> <img src="assets/drapeaux/it.png" height="20" alt="Italiano" title="Italiano"> <img src="assets/drapeaux/nl.png" height="20" alt="Nederlands" title="Nederlands">

</div>

**Les vidéos et la musique de jw.org, bien rangées et toujours à jour.**

Vous avez un dossier rempli de vidéos aux noms incompréhensibles ? L'application les reconnaît, les renomme et les range. Elle télécharge aussi celles qui vous manquent.

- 📁 **Ranger** : reconnaît les vidéos que vous avez déjà, les renomme clairement et les classe par catégorie.
- ⬇️ **Télécharger** : tout jw.org ou seulement ce que vous cochez, dans la langue et la qualité de votre choix.
- 🔄 **Rester à jour** : signale les nouvelles vidéos et celles qui ont changé sur jw.org.
- 💬 **Sous-titrer** : récupère les sous-titres et transcrit les vidéos qui n'en ont pas, directement sur votre ordinateur.
- 🎵 **Écouter** : garde l'audio des vidéos en MP3 ou M4A, et télécharge les audios de jw.org, dont la musique.
- 🔎 **Retrouver** : cherche une vidéo par un mot de son titre.
- 🔗 **Exporter** : crée la liste des vidéos avec leurs liens.

Rien n'est renommé ni déplacé sans votre accord.


<div align="center">

[🚀 Démarrer](#-démarrer-en-3-étapes) · [💻 Installer](#-installer-et-ouvrir-lapplication) · [✨ Fonctions](#-ce-que-fait-lapplication) · [🎵 Audio](#-laudio-et-la-musique) · [🎨 Confort](#-confort) · [❓ Questions](#-questions-fréquentes) · [📬 Contact](#-contact)

</div>

<p align="center"><img src="assets/capture-principale.png" width="820" alt="Fenêtre principale : catégories de jw.org à gauche, vidéos à droite"></p>

<p align="center">
<img src="assets/capture-activite.png" width="400" alt="Fenêtre Activité après une analyse du dossier racine">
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
| 💬 **Sous-titres** | En fichier séparé .srt ou .vtt, avec le même nom que la vidéo. Clic droit sur une vidéo pour récupérer les siens seulement, ou réglage « Sous-titres seuls » pour ne pas télécharger la vidéo. Conversion en document Word ou PDF. |
| 🎙️ **Sous-titres automatiques** | Pour une vidéo sans sous-titres, ou n'importe quel fichier de votre disque (Outils › Transcription d'une vidéo…) : [Whisper](https://github.com/openai/whisper) (OpenAI, via [whisper.cpp](https://github.com/ggml-org/whisper.cpp)) tourne sur votre PC, rien n'est envoyé sur internet. Trois modèles au choix, et une puissance réglable pour les petits PC. |
| 🎵 **Audio des vidéos** | Gardez la vidéo, la vidéo et l'audio, ou l'audio seul, en MP3 ou M4A. |
| 🎶 **Audios de jw.org** | La musique, les autres audios et les publications lues (Bible, livres, revues), dans une branche « Audio » de l'arbre. |
| 📝 **Mise en page des transcriptions** | Vos scripts Word avec une mise en page prête ou la vôtre. |
| 🆕 **Nouveautés** | Affiche les vidéos et les audios parus ou mis à jour sur le dernier jour, 7, 15 ou 30 jours. |
| 🔗 **Liens et recherche** | Collez un lien jw.org (vidéo, catégorie, article) ou cherchez dans tout le catalogue. |
| 📄 **Exports PDF et Excel** | Une liste de vos vidéos, dans l'ordre de jw.org. L'Excel contient l'orateur, le script et le lien jw.org, et peut ne reprendre que les fichiers cochés. |

## 🛟 Rien ne se fait sans vous

- **Aucun fichier n'est supprimé** par l'analyse ou le contrôle : les vidéos sont mises de côté dans des dossiers comme « _Doublons » ou « _Retirées de jw.org ».
- **Seules les lignes que vous cochez** sont appliquées.
- Les fichiers déjà présents ne changent de nom ou de place qu'après votre validation.

## 🚀 Démarrer en 3 étapes

1. **Téléchargez** le fichier de votre système depuis la [dernière version](https://github.com/tst-jw/jw-video-downloader/releases/latest) ([quel fichier ?](#-installer-et-ouvrir-lapplication)). Pas d'installation : il suffit de le lancer.
2. **Répondez à trois questions** au premier lancement : le dossier de vos fichiers, leur rangement et la qualité. Vos choix sont gardés aux versions suivantes et se changent dans les Paramètres.
3. **Cochez et téléchargez** : cliquez sur une catégorie à gauche, cochez, puis « Télécharger les fichiers cochés ».

<p align="center"><img src="assets/animation.gif" width="700" alt="Animation : cocher des vidéos, les télécharger, les retrouver rangées dans leur dossier"></p>

L'application vous prévient quand une nouvelle version est disponible et se met à jour toute seule.
Le Guide complet s'ouvre avec la touche **F1** ou **Aide › Guide** (texte dans [GUIDE.md](GUIDE.md)).

## 💻 Installer et ouvrir l'application

Windows et macOS affichent un avertissement au premier lancement, car l'application n'est pas signée (une signature coûte cher pour un projet gratuit). **Ce n'est pas un virus** : le code est ouvert et chacun peut le lire ici. Téléchargez toujours l'application depuis la page [Releases](https://github.com/tst-jw/jw-video-downloader/releases/latest) de ce dépôt, et nulle part ailleurs.

| Système | Version requise | Fichier à télécharger |
|---|---|---|
| 🪟 **Windows** | 10 ou 11 | `jw-video-downloader.exe` |
| 🍎 **macOS** | 12 ou plus récent, puce Apple (M1 ou plus récent) | `jw-video-downloader-macos-arm64.zip` |
| 🐧 **Linux** | PC 64 bits, Ubuntu 22.04 ou plus récent, et équivalents | `jw-video-downloader-linux-x86_64.AppImage` |
| 📱 Android, iPhone, iPad | ❌ Jamais : les fichiers sont trop volumineux | aucun |

<details>
<summary><b>🪟 Windows</b> : premier lancement et Defender</summary>
<br>

**Premier lancement.** Si « Windows a protégé votre ordinateur » (SmartScreen) s'affiche, faites ces deux clics. Le message ne revient plus pour ce fichier.

| 1. Informations complémentaires | 2. Exécuter quand même |
|---|---|
| <img src="assets/smartscreen-1.png" width="360" alt="SmartScreen : lien « Informations complémentaires »"> | <img src="assets/smartscreen-2.png" width="360" alt="SmartScreen : bouton « Exécuter quand même »"> |

**Si Defender bloque l'application** (il signale parfois à tort un programme récent) : ouvrez **Sécurité Windows › Protection contre les virus et menaces › Historique de protection**, puis autorisez-la.

</details>

<details>
<summary><b>🍎 macOS</b> : les quatre étapes en images, mises à jour, PDF</summary>
<br>

Décompressez le fichier, glissez **JW Video Downloader** dans **Applications** et ouvrez-la, puis suivez ces quatre étapes.

| Ce que macOS affiche | Ce qu'il faut faire |
|---|---|
| <img src="assets/macos-1-bloque.png" width="260" alt="Élément « JW Video Downloader.app » non ouvert"> | **1.** Cliquez sur **Terminé**, pas sur « Placer dans la corbeille ». |
| <img src="assets/macos-2-reglages.png" width="460" alt="Réglages Système, Sécurité : « JW Video Downloader.app » a été bloqué pour protéger votre Mac"> | **2.** Ouvrez **Réglages Système › Confidentialité et sécurité**, descendez jusqu'à **Sécurité** et cliquez sur **Ouvrir quand même**. |
| <img src="assets/macos-3-confirmer.png" width="260" alt="Ouvrir « JW Video Downloader.app » ?"> | **3.** Cliquez encore sur **Ouvrir quand même**. |
| <img src="assets/macos-4-mot-de-passe.png" width="230" alt="Vous tentez d'ouvrir une app susceptible d'endommager votre Mac"> | **4.** Confirmez avec Touch ID, ou cliquez sur **Utiliser le mot de passe…**. |

**Si macOS refuse une mise à jour**

L'application se met à jour toute seule, mais macOS peut demander une autorisation. Ouvrez **Réglages Système › Confidentialité et sécurité › Gestion des apps**, activez **JW Video Downloader**, puis relancez la mise à jour. macOS peut le redemander après une nouvelle version.

<p align="center"><img src="assets/macos-gestion-des-apps.png" width="584" alt="Gestion des apps : interrupteur de JW Video Downloader"></p>

**Créer des PDF.** Les PDF sont créés avec Chrome, Edge, Brave, Chromium ou LibreOffice. Sans l'un d'eux, l'application crée une page web à la place.

</details>

<details>
<summary><b>🐧 Linux</b> : rendre le fichier exécutable, PDF</summary>
<br>

**Premier lancement.** Clic droit sur le fichier › **Propriétés** › autorisez son exécution comme un programme, puis double-cliquez dessus.

**Créer des PDF.** Les PDF sont créés avec Chrome, Edge, Brave, Chromium ou LibreOffice. Sans l'un d'eux, l'application crée une page web à la place.

</details>

## 🎵 L'audio et la musique

- **L'audio d'une vidéo** : dans **Paramètres › Téléchargement**, gardez la vidéo, la vidéo et l'audio, ou l'audio seul. Un clic droit sur une vidéo permet aussi de télécharger son audio seul. Il est rangé à côté de la vidéo, sous le même nom.
- **MP3 ou M4A** : le MP3 est lu partout, avec trois qualités et le titre et l'image de la vidéo ; le M4A reprend l'audio d'origine sans conversion.
- **Les audios de jw.org** : la branche « Audio » de l'arbre propose la musique et les autres audios. Vos dossiers « Vidéo » et « Audio » restent séparés.
- **La Bible, les livres et les revues lus** : sous « Audio », les publications enregistrées en MP3, par livre ou par année.

## 📘 Vous utilisez JW Library ?

> [!WARNING]
> Ne choisissez pas comme dossier racine celui où JW Library garde ses vidéos (en général « Vidéos\JW Library »). JW Library gère elle-même ses fichiers : les renommer ou les déplacer l'empêcherait de les retrouver.

- Si vous choisissez quand même ce dossier, n'utilisez ni le renommage ni le classement par dossiers. L'application vous prévient et propose de les désactiver.
- Les vidéos téléchargées doivent encore être prises en charge dans JW Library : cliquez sur le petit nuage de **chaque vidéo, séparément**.

## 💾 Garder toutes les vidéos hors ligne

Vous pouvez télécharger toutes les vidéos et tous les audios de jw.org et les garder sur un disque, au cas où internet serait coupé chez vous ou dans le monde. Il faut beaucoup de place : **un disque de 500 Go est conseillé** pour une langue.

| Qualité | Sans audiodescription | Avec audiodescription |
|---|---:|---:|
| **1080p** | 315 Go | 404 Go |
| **720p** (conseillée) | 300 Go | 372 Go |
| **480p** | 183 Go | 225 Go |
| **360p** | 105 Go | 128 Go |
| **240p** | 56 Go | 68 Go |

Vidéos en français, mesuré le 23 décembre 2026 : 3 297 vidéos sans audiodescription, 4 077 avec. Toutes les vidéos n'existent pas en 1080p ; dans ce cas, la qualité juste en dessous est comptée.

### Et les audios ?

| Audios | Fichiers | Durée | Place |
|---|---:|---:|---:|
| 🎵 **Musique** | 729 | 39 h | 4,2 Go |
| 🎙️ **Autres audios** (émissions, assemblées, drames) | 150 | 168 h | 5,8 Go |
| 📖 **Bible** lue | 1 189 | 98 h | 2,9 Go |
| 📚 **Livres** lus (29 livres) | 1 376 | 215 h | 5,9 Go |
| 📰 **Revues** lues depuis 2011 (355 numéros) | 2 870 | 465 h | 11,5 Go |
| **Tous les audios** | **6 314** | **985 h** | **30 Go** |

Audios en français, mesurés le 30 décembre 2026.

**Tout garder, vidéos en 720p et tous les audios : environ 330 Go** (402 Go avec l'audiodescription). Le disque de 500 Go reste suffisant.

## 🎨 Confort

| Réglage | Ce que vous avez |
|---|---|
| 🌓 **Apparence** | Claire, sombre ou comme votre système. |
| 🌍 **Sept langues** | <img src="assets/drapeaux/fr.png" height="20" alt="Français" title="Français"> <img src="assets/drapeaux/gb.png" height="20" alt="English" title="English"> <img src="assets/drapeaux/es.png" height="20" alt="Español" title="Español"> <img src="assets/drapeaux/br.png" height="20" alt="Português (Brasil)" title="Português (Brasil)"> <img src="assets/drapeaux/de.png" height="20" alt="Deutsch" title="Deutsch"> <img src="assets/drapeaux/it.png" height="20" alt="Italiano" title="Italiano"> <img src="assets/drapeaux/nl.png" height="20" alt="Nederlands" title="Nederlands"><br>Et des vidéos dans toutes les langues proposées par jw.org. |
| 🔎 **Recherche rapide** | Filtre avec l'astérisque (« traduc* »), colonnes triables et redimensionnables. |
| 🖱️ **Clic droit** | Ouvrir, copier ou envoyer un lien, y compris pour JW Library. Une colonne « Lien » ouvre aussi la page sur jw.org. |
| ⌨️ **Raccourcis** | F1 ouvre le Guide, Échap ferme les fenêtres. |
| 📒 **Journal** | Un seul fichier (CSV, TXT ou HTML), dans le dossier de votre choix. |
| 🧹 **Ménage** | « Vider le cache » montre la taille de chaque élément avant d'effacer. |

## ❓ Questions fréquentes

### Avant de commencer

<details>
<summary><b>Est-ce gratuit et autorisé ?</b></summary>
<br>

Oui, c'est gratuit. Les conditions d'utilisation de jw.org permettent les applications gratuites et non commerciales qui téléchargent des fichiers depuis la partie publique du site, pour un usage personnel. Voir [plus bas](#️-conditions-dutilisation-de-jworg).

</details>

<details>
<summary><b>Mes données sont-elles envoyées quelque part ?</b></summary>
<br>

Non. L'application se connecte à jw.org pour le catalogue et les fichiers, à GitHub pour les mises à jour, et à Hugging Face pour télécharger un modèle Whisper si vous utilisez la transcription. La transcription se fait sur votre ordinateur.

</details>

<details>
<summary><b>Où est le programme et comment créer un raccourci ?</b></summary>
<br>

Il n'y a pas d'installation : le programme reste là où vous l'avez mis, souvent dans Téléchargements. Dans l'application, **Paramètres › Général** montre son emplacement, et le bouton **Créer un raccourci sur le Bureau** pose une icône à double-cliquer.

</details>

<details>
<summary><b>Existe-t-il une version pour téléphone ?</b></summary>
<br>

Non. Vous pouvez en revanche copier vos fichiers de l'ordinateur vers votre téléphone.

</details>

### Télécharger

<details>
<summary><b>Quelle qualité choisir, et quelle place prévoir ?</b></summary>
<br>

La 720p convient à la plupart des écrans. La place libre est vérifiée avant chaque téléchargement. Voir [le tableau des tailles](#-garder-toutes-les-vidéos-hors-ligne).

</details>

<details>
<summary><b>Le téléchargement s’est arrêté</b></summary>
<br>

Relancez le même téléchargement : il reprend là où il s'était arrêté.

</details>

<details>
<summary><b>Puis-je tout télécharger en une fois ?</b></summary>
<br>

Oui : « Tout cocher », puis « Télécharger les fichiers cochés ». Les audios ne sont cochés avec le reste que si vous activez le réglage prévu.

</details>

### Audio

<details>
<summary><b>Comment écouter dans la voiture ou les transports ?</b></summary>
<br>

Choisissez le MP3, puis copiez les fichiers sur votre téléphone ou sur une clé USB.

</details>

<details>
<summary><b>MP3 ou M4A ?</b></summary>
<br>

Le MP3 est lu partout. Le M4A reprend l'audio d'origine sans conversion, donc sans perte.

</details>

### Mes fichiers

<details>
<summary><b>Mes fichiers peuvent-ils changer sans mon accord ?</b></summary>
<br>

Non. Les fichiers déjà présents ne changent de nom ou de place qu'après votre validation, et seules les lignes cochées sont appliquées.

</details>

<details>
<summary><b>Pourquoi proposer de déplacer mes vidéos dans « Vidéo » ?</b></summary>
<br>

Pour les séparer des audios. C'est une proposition : si vous refusez, elles sont toujours reconnues et ne sont pas retéléchargées. Aucun déplacement n'est proposé pour un dossier de JW Library.

</details>

<details>
<summary><b>Et si j’utilise JW Library ?</b></summary>
<br>

Ne choisissez pas son dossier comme dossier racine. Voir [l'explication](#-vous-utilisez-jw-library-).

</details>

<details>
<summary><b>Une vidéo n’est pas reconnue</b></summary>
<br>

Elle est listée dans « Non reconnues » par « Analyser le dossier racine », où vous pouvez indiquer son vrai titre.

</details>

<details>
<summary><b>Où voir ce qui s’est passé ?</b></summary>
<br>

« Aide › Afficher le journal » liste les téléchargements et les erreurs.

</details>

## ⚖️ Conditions d'utilisation de jw.org

Ce type de logiciel est permis par jw.org. Ses [conditions d'utilisation](https://www.jw.org/fr/conditions-d-utilisation/) autorisent de regarder et de télécharger les vidéos et les publications pour un usage personnel et non commercial, et précisent que cela « n'interdit pas la diffusion d'applications gratuites et non commerciales conçues pour télécharger des fichiers électroniques depuis la partie publique du site, par exemple des fichiers EPUB, PDF, MP3 et MP4 ».

En pratique : cette application est gratuite, sans but commercial, et ne contient aucun contenu de jw.org ; elle télécharge seulement les fichiers publics, depuis les liens officiels. De votre côté, gardez les fichiers pour votre usage personnel : n'en publiez pas sur un autre site, un réseau social ou une autre application, et ne les utilisez pas à des fins commerciales. Lisez les conditions complètes pour être sûr.

## 📜 Licences

L'application est sous [licence MIT](LICENSE). Elle inclut LAME (LGPL) pour les MP3, Whisper et whisper.cpp (MIT) pour la transcription, et la police Selawik (OFL) : voir [LICENCES-TIERS.md](LICENCES-TIERS.md).

## 📬 Contact

Un bug, une idée ? Utilisez « Aide > Signaler un bug ou proposer une amélioration… » dans l'application, ou remplissez un [formulaire sur GitHub](https://github.com/tst-jw/jw-video-downloader/issues/new/choose) (un compte GitHub est nécessaire).

Nouveautés de chaque version, depuis la première : [CHANGELOG.md](CHANGELOG.md).

---

<div align="center">
<sub>
Projet personnel, gratuit et non officiel, réalisé par <b>tst-jw</b>.<br>
Il n'est ni affilié à jw.org ni approuvé par ses éditeurs. Les vidéos restent la propriété de leurs auteurs : respectez les conditions d'utilisation de jw.org.<br>
Écrit en Rust. Code sous <a href="LICENSE">licence MIT</a>.
</sub>
</div>
