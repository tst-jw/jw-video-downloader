# Proposition mobile : MP3 audio uniquement

## Parcours validable maintenant (PWA indépendante)
- Import explicite d'un fichier audio/vidéo local dont le traitement est autorisé.
- Trois qualités MP3, lecture du résultat, sauvegarde sous un nom de fichier nettoyé.
- Conversion serveur privé avec FFmpeg/libmp3lame, aucune URL distante et aucune acquisition automatique de média.
- 25 Mio, 10 minutes, un job à la fois, fichiers temporaires supprimés, aucune modification du fichier source.
- Tests HTTP, contrôles MP3 FFprobe, décodage réel, fichiers invalides et sans audio, limite de taille/durée, qualité, origine/client, concurrence et régression PWA. Voir test_mp3_export.py.

## Noyau natif préparé
Le prototype C streaming commun se trouve dans ../mobile-mp3 : six encodages mono/stéréo à 96/128/192 kb/s vérifiés sur Mac avec libmp3lame. Vérification du flux, de la durée, du nombre de canaux et du décodage. Le prototype a ensuite été intégré dans une branche native séparée, sans modifier la PR mobile existante.

## Version native iOS/Android — intégration DEV et étapes suivantes
- Ajouter le réglage de sortie MP4, MP3, les deux (MP4 par défaut pour préserver les comportements).
- S'il existe une piste audio compatible et autorisée, privilégier la source audio plutôt que le téléchargement vidéo complet; sinon convertir le média local vérifié.
- Android : MediaExtractor/MediaCodec pour le décodage par blocs, bibliothèque MP3 native portable compilée séparément pour ARM64 et x86_64; sortie via SAF, ne pas utiliser le cache Whisper mono 16 kHz pour le MP3.
- iOS : AVAssetReader/AVAudioConverter pour le PCM, même encodeur portable, fichier exportable avec le sélecteur système. Bibliothèque à compiler séparément pour simulateur et appareil, vérifier licence et conditions de redistribution.
- Écriture dans un fichier temporaire, validation du flux audio, transfert atomique ou mécanisme vérifié existant, non-écrasement, empreinte du MP3 enregistrée distinctement de celle de la vidéo. Annulation et nettoyage.
- Procéder par tests synthétiques sur tous les formats/canaux, absence de piste, disque plein, annulation, conflit de nom, reprise, classement, lecture, export et régression des parcours existants. Puis émulateurs et appareils physiques (iPhone/Android).
- Pas de signature iOS native, pas de test x86_64 d'exécution ou de validation physique de ce nouveau parcours revendiqués avant preuves.

Il s'agit d'une contribution DEV séparée, à faire valider par le mainteneur; aucune fusion automatique.

## Résultats de validation DEV — 30 décembre 2026
- 43 tests Python PASS (dont requêtes HTTP réelles MP3 et régressions existantes), plus 1 test de navigateur Chromium en fenêtre mobile émulée : import, conversion, métadonnées audio et téléchargement réel, MP3 décodé ensuite; total 44/44 tests automatisés PWA.
- 6/6 sorties du noyau C sur Mac décodées et vérifiées, ainsi que contrôles d'arguments, flux vide, erreur de destination et état après finalisation.
- JavaScript : syntaxe app.js et sw.js vérifiée. Le premier essai navigateur a été corrigé pour inspecter les métadonnées du lecteur plutôt que de contourner la CSP qui bloque l'accès fetch au blob.
- Aucun test de cette nouvelle PWA sur téléphone physique et aucun déploiement. La validation Android native physique distincte est documentée ci-dessous.

## Mise à jour native — 30 décembre 2026
- [Comparer le code natif à la PR mobile initiale](https://github.com/jonathanalvaromartins-gif/jw-video-downloader/compare/dev/mobile-ios-android-proposal...dev/mobile-mp3-native-local). Commit source ece590cb7cc687c6b3a998a3a548084ca72a32d2. La branche de la PR nº 1 n'a pas été modifiée.
- Bibliothèques LAME 4.0 compilées depuis l'archive source vérifiée pour Android ARM64/x86_64, iOS appareil ARM64 et simulateur ARM64. Aucun binaire tiers redistribué. Le code natif offre une conversion locale d'un fichier audio/vidéo déjà téléchargé, avec conservation du fichier source et export via les sélecteurs existants.
- Android physique Pixel 8a Android 15, matrice Firebase matrix-22v0agomc6mrj, FINISHED SUCCESS, 8/8 contrôles nommés (3 débits MP3 avec décodage réel, WAV stéréo, source intacte, fichier sans audio, annulation, débit invalide). APK DEV exact SHA-256 0a60a8919b4e291cc78a4b8e88c05ee1f677f02c4e9f215f24a8f475115dfd89. Facturation désactivée avant soumission.
- iOS simulateur iPhone 17 Pro Max, iOS 26.5 ARM64 : XCTest 7/7, trois débits MP4 vers MP3, WAV stéréo, source préservée, interruptions et entrées invalides. Compilation appareil ARM64 non signée réussie. Le simulateur générique x86_64 n'est pas pris en charge dans ce candidat. Aucun test de cette fonctionnalité sur iPhone physique.
- À cette première étape, le choix automatique MP4/MP3/les deux restait ouvert. Voir la mise à jour suivante.

## Sélecteur de sortie — deuxième itération DEV, 30 décembre 2026
- Nouveau commit natif : `9d8a7ee768034268fad392ebaa06bbc3f8054dbd`. Android et iOS : MP4, MP3, ou les deux depuis la sélection, avec confirmation des droits. Le mode MP4 existant est conservé. Android : les sous-titres séparés restent à intégrer au nouveau chemin audio.
- APK Android DEV SHA-256 `690f6f9753f453fe0c6b0cf3d5005cdd9d1ca99ba6490629610362f7641b9aad` : compilation et signature debug vérifiées, 5/5 contrôles de nom et débit et test de politique existant PASS. **La preuve Firebase 8/8 concerne exclusivement l'ancien APK 0a60a891..., pas ce nouvel APK.**
- iOS ARM64 : compilation simulateur et appareil non signé réussies; 8/8 XCTest sur iPhone 17 Pro Max simulé iOS 26.5, dont le contrôle des trois formats de sortie et sept contrôles réels du convertisseur local.
- PWA : raccourci par carte pour ouvrir le convertisseur de fichier local; pas de récupération automatique ou de publication. 44/44 tests de régression, dont Chrome en fenêtre mobile avec catalogue fictif, clic raccourci, import synthétique, conversion, lecture métadonnées et téléchargement décodé.
- Non validé : exécution bout en bout de la nouvelle sélection native sur Android physique/iPhone, reprise/classement/SRT du nouveau chemin, exécution x86_64, signature iOS et obligations de distribution LGPL. Aucun achat ni test cloud supplémentaire.

## Régression Android hors ligne — troisième itération DEV, 30 décembre 2026
- Même nouvel APK exact `690f6f9753f453fe0c6b0cf3d5005cdd9d1ca99ba6490629610362f7641b9aad` : émulateur Android 35 ARM64 isolé, 8/8 contrôles instrumentés réels du convertisseur local PASS, code -1.
- 5/5 contrôles supplémentaires sur ce même APK : autorisation SAF réelle dans un dossier de test isolé, MP3 seul, MP4+MP3, collision/absence d'écrasement et cache conservé, source préservée. Code instrumentation -1. Source du test dans le commit natif `dc8de28b1aa88347ec484b6c4325cde43eb9b695`; QA APK `968b4cddf72da126b622c58af6b738955e297cc30f7cca77ca803aec2ceaa7fc`.
- Deux MP3 réellement exportés puis décodés sur Mac, mono, durée 2,063625 s, empreinte commune `0018bb4d18832c04a48e82183646cce18b2b8c6ca65e45512615952d48a3bb9e`; le MP4 exporté était identique à la source synthétique (`af209c1a6ce0156a504c89a28bd1ffaeff6d22da45c87e7df1817a5a6e4a307a`). Aucun MP4 créé en mode MP3 seul.
- Test du chemin de production sur cache prérempli, taille et MD5 exacts, réseau HTTPS bloqué par le test. Ne constitue pas une preuve de téléchargement distant ni de test UI du sélecteur. Aucun nouveau Firebase, aucun achat; émulateur arrêté.
- Restent ouverts : nouvelle preuve Android physique, iPhone physique (indisponible), chaîne iOS de sélection bout en bout, reprise réseau/SRT du nouveau chemin et emballage/licence LAME avant diffusion. Checklist de distribution dans le README natif (pas de feu vert juridique ou publication binaire).

## PWA hors ligne — quatrième itération DEV, 30 décembre 2026
- Régression complète : 46 tests PASS, aucun échec. Bibliothèque : 7/7 contrôles dans Chrome (fenêtre mobile) avec réseau coupé via CDP : consentement/import, rechargement complet et restauration, catalogue enregistré, métadonnées audio/vidéo, lecture SRT texte, export MP3 octet-identique, retrait persistant sans modification de l'original.
- Convertisseur navigateur facultatif : 3/3 débits 96/128/192 kb/s, MP4 synthétique de 2 s décodé par Web Audio puis encodé en Worker. Serveur HTTP de test réellement arrêté avant rechargement/conversion, réseau Chrome coupé, 3 fichiers exportés puis décodés et débits vérifiés par FFmpeg/ffprobe. Aucune acquisition externe de média.
- Encodeur lamejs 1.2.1 préparé pour cette QA locale uniquement à partir d'une archive npm vérifiée, LGPL-3.0 déclaré. SHA-256 du JS exact dans README. Encodeur facultatif absent du dépôt; aucune diffusion ni validation de licence revendiquées.
- Bibliothèque locale limitée à 300 Mio, stockage navigateur susceptible d'éviction. La PWA conserve les pages de catalogue consultées; la consultation SRT est textuelle. Le mode MP3 local est limité à 10 Mio/120 s. Whisper PWA exige encore le serveur; Safari/iPhone physique et nouveaux parcours natifs physiques restent ouverts. Aucun achat ni changement système.

- Optimisation suivante : sauvegarde directe du résultat MP3 dans IndexedDB, nom distinguant le débit, sans fichier intermédiaire ni réimport. Les 3 résultats (96/128/192) restaurés après rechargement hors ligne avec serveur arrêté; 46/46 tests après cette modification. Contrôle du catalogue de la validation iPhone maintenu strictement réseau (copie en cache non acceptée).
