# Passer Neo Calendar sur le Play Store

État au 2026-12-09. Tout ce qui suit a été lu dans la documentation de Google
le jour même (sources en bas). Rien n'est encore créé côté Play.

## Pourquoi le Play Store

Hors d'un store, Android n'installe un APK que si l'app qui le pose a
l'autorisation « installer des applis inconnues ». Si l'utilisateur la retire
(cas d'un ami en 1.81), plus aucune mise à jour ne passe. Le Play Store est
préinstallé et n'a pas besoin de cette autorisation : c'est la seule voie qui
marche sur tous les téléphones sans réglage. Il enregistre aussi l'app
d'office pour la vérification des développeurs de 2027, sans la limite de
50 appareils du compte gratuit.

## Ce qu'Ahmed seul peut faire

| Étape | Durée | Note |
|---|---|---|
| Créer un compte Play Console « Pour vous » sur ahmedmili.dev | 10 min | Le compte Google ne peut plus être changé ensuite |
| Payer 25 $ (une fois) | 2 min | Visa, Mastercard ou Amex ; **cartes prépayées refusées** |
| Vérifier son identité (pièce d'identité) | 10 min + délai de Google | Délai non publié |
| Vérifier un téléphone avec l'app Play Console | 5 min | Obligatoire pour un compte personnel |
| Transférer `com.ahmedmili.neocalendar` depuis l'Android Developer Console | quelques min | Réglages → « Transferts de noms de packages » ; sinon le Play refusera ce nom |
| Envoyer la clé de signature actuelle à Play App Signing | 10 min | Pour que les installations GitHub passent au Play **sans désinstaller** |
| Lister les adresses Gmail des testeurs | — | Test interne : 100 au plus |

## Ce qui bloque techniquement, et la parade

1. **`MANAGE_EXTERNAL_STORAGE` (accès à tous les fichiers).** L'app range ses
   notes dans `/storage/emulated/0/Neo Calendar` grâce à cette autorisation.
   Google la réserve à quelques usages (gestionnaires de fichiers,
   sauvegarde…) et exige un formulaire ; un calendrier n'en relève pas.
   L'app Android officielle de Syncthing a d'ailleurs été abandonnée fin 2024,
   en partie à cause des règles du Play sur ces autorisations.
   **Parade :** la version Play garde les notes dans l'espace privé de l'app
   (le plus rapide au lancement, sans autorisation). **Décision d'Ahmed
   requise** : quelqu'un qui passe du GitHub au Play doit retrouver ses notes ;
   il faut prévoir comment elles arrivent du dossier visible vers l'espace
   privé (copie vérifiée tant que l'autorisation existe encore, comme
   `VisibleMigration` l'a fait dans l'autre sens).
2. **La mise à jour intégrée.** Le Play interdit qu'une app se mette à jour
   elle-même, et réserve `REQUEST_INSTALL_PACKAGES` aux apps dont c'est la
   fonction principale. **Réglé** : depuis la branche de la 2.0, l'updater
   intégré n'existe plus (mises à jour par Obtainium). Reste
   `REQUEST_DELETE_PACKAGES` (désinstaller l'ancienne app
   `com.ahmed.neocalendar`) à retirer de la version Play.
3. **Version d'Android visée.** Depuis le 31 août 2026, une nouvelle app doit
   viser l'API 36 (Android 16) ; l'app vise 35. À monter et à tester
   (retour prédictif, orientation ignorée sur grands écrans, etc.).
4. **Format.** Le Play veut un Android App Bundle (`bundleRelease`, `.aab`).
5. **Déclarations dans la console.** `USE_EXACT_ALARM` (calendrier : usage
   permis), service au premier plan `specialUse` (synchronisation Syncthing),
   formulaire « sécurité des données », questionnaire de classification,
   **URL de politique de confidentialité** (une page publique à créer, par
   exemple sur le site GitHub Pages du dépôt).

## Ordre conseillé

1. Ahmed : compte, paiement, identité, téléphone (peut se faire en parallèle
   du reste ; seul le délai de Google est inconnu).
2. Code : API 36, variante Play, stockage privé et passage des notes
   (le plus long, à concevoir avec Ahmed).
3. Console : fiche de l'app, déclarations, politique de confidentialité.
4. Test interne avec les amis (lien d'inscription, puis le Play Store fait
   les mises à jour tout seul).
5. Plus tard, si l'app doit être publique : test fermé avec 12 testeurs
   pendant 14 jours, puis demande de passage en production.

## Ce qui reste vrai pour la version GitHub

Depuis la branche `feature/android-auto-update` (future 2.0), l'app n'a plus
d'updater intégré ni `REQUEST_INSTALL_PACKAGES` : les mises à jour passent par
Obtainium. L'obstacle 2 ci-dessus est donc déjà levé pour les deux versions.

## Sources

- Frais et étapes du compte : <https://support.google.com/googleplay/android-developer/answer/6112435>
- Tests (interne, fermé, ouvert) : <https://support.google.com/googleplay/android-developer/answer/9845334>
- Règle des 12 testeurs / 14 jours : <https://support.google.com/googleplay/android-developer/answer/14151465>
- `REQUEST_INSTALL_PACKAGES` : <https://support.google.com/googleplay/android-developer/answer/12085295>
- Mise à jour hors Play interdite : <https://support.google.com/googleplay/android-developer/answer/9888379>
- `MANAGE_EXTERNAL_STORAGE` : <https://support.google.com/googleplay/android-developer/answer/10467955>
- Version d'API visée : <https://support.google.com/googleplay/android-developer/answer/11926878>
- Play App Signing : <https://support.google.com/googleplay/android-developer/answer/9842756>
- Pose sans appui (`setRequireUserAction`) : <https://developer.android.com/reference/android/content/pm/PackageInstaller.SessionParams#setRequireUserAction(int)>
- Vérification des développeurs : <https://developer.android.com/developer-verification>
- Abandon de syncthing-android : <https://forum.syncthing.net/t/discontinuing-syncthing-android/23002>
