# Android : mises à jour sans autorisation perdue, et passage au Play Store

Date : 2026-12-09 (nuit, travail autonome après « #jedors »). Branche
`feature/android-auto-update`, rien de livré.

## Pourquoi

Un ami d'Ahmed, en 1.81, a dû réinstaller Neo Calendar : la mise à jour ne
passait plus. Il avait retiré à Opera l'autorisation « installer des applis
inconnues », et Neo Calendar ne l'avait pas non plus. Ahmed veut :

- que ce soit le plus simple possible pour n'importe qui ;
- que les mises à jour se fassent toujours toutes seules ;
- idéalement, que ça marche même sans cette autorisation (« on doit pouvoir
  fonctionner sans ») ;
- être prêt pour la vérification des développeurs Google, mondiale en 2027.

## Ce qui est vrai sur Android (vérifié le 2026-12-09)

- Depuis Android 8, seule une app que l'utilisateur a autorisée à « installer
  des applis inconnues » peut poser un APK (`REQUEST_INSTALL_PACKAGES` +
  réglage par app). Aucun contournement hors store.
- Une app qui a cette autorisation peut **se mettre à jour elle-même sans
  appui** (`PackageInstaller.SessionParams.setRequireUserAction(
  USER_ACTION_NOT_REQUIRED)`) si l'APK posé vise au moins : API 29 sur
  Android 12, 30 sur 13, 31 sur 14, 33 sur 15, 34 sur 16, 35 sur 17. Le cas
  « l'installateur se met à jour lui-même » est explicitement couvert. Sinon
  le système renvoie `STATUS_PENDING_USER_ACTION` : il faut toujours savoir
  le gérer.
- Seuls les stores préinstallés (Play Store, Galaxy Store, GetApps)
  installent sans cette autorisation. Pour tous les téléphones : Play Store.
- Play Store : 25 $ une fois, carte bancaire non prépayée, pièce d'identité ;
  vérification d'un téléphone avec l'app Play Console ; test interne jusqu'à
  100 testeurs, possible avant la fin de la configuration, sans la règle des
  12 testeurs / 14 jours (qui ne vaut que pour la production).
- Sur le Play Store, une app **ne peut pas se mettre à jour elle-même** et
  `REQUEST_INSTALL_PACKAGES` est réservé aux apps dont c'est la fonction
  principale ; `MANAGE_EXTERNAL_STORAGE` est soumis à déclaration et réservé à
  quelques usages ; les nouvelles apps et mises à jour doivent viser l'API 36
  depuis le 2026-08-31. Play App Signing accepte la clé de signature actuelle.

## Deux chantiers

### A. Version GitHub : ne plus jamais rester bloqué (cette nuit)

1. **Autorisation retirée ou jamais donnée** : quand une mise à jour est prête
   et que `canRequestPackageInstalls()` est faux, un bandeau sur l'écran
   principal (pas seulement dans le tiroir) dit « Autorisez Neo Calendar à
   installer ses mises à jour » avec un bouton qui ouvre directement
   `ACTION_MANAGE_UNKNOWN_APP_SOURCES` pour l'app. Au retour, la pose reprend
   d'elle-même. Rien avant le premier écran (lancement rapide).
2. **Pose sans appui (Android 12+)** : l'APK vérifié est posé par une session
   `PackageInstaller` en `USER_ACTION_NOT_REQUIRED`, quand l'app n'est plus à
   l'écran (10 s après `onStop`, annulé si l'utilisateur revient), pour ne
   jamais fermer l'app sous ses doigts. Les récepteurs
   `MY_PACKAGE_REPLACED` existants réarment rappels et synchro. Si le système
   demande malgré tout une confirmation, on retombe sur la pastille
   « Mettre à jour » actuelle. Android 8 à 11 : la pastille, comme aujourd'hui.
3. **La notification « prête »** ne lance plus l'installateur en direct : elle
   rouvre l'app, qui passe par le même chemin (autorisation vérifiée).
4. Vérifications inchangées (SHA-256, nom de paquet, versionCode, certificat
   identique) : rien n'est posé qui ne les passe.

Écartés : demander l'autorisation au premier lancement de toute façon (un
écran de plus pour tout le monde, alors qu'on peut la demander au moment où
elle sert et la redemander si elle disparaît) ; WorkManager pour poser l'app
fermée (une app de téléphone est reprise, pas lancée, cf. mémoire
« mises à jour sans question »).

### B. Play Store (préparé cette nuit, décidé par Ahmed)

Obstacles, du plus lourd au plus léger :

1. **Stockage** : le dossier visible `/storage/emulated/0/Neo Calendar`
   repose sur `MANAGE_EXTERNAL_STORAGE`. Une version Play devra garder les
   notes dans l'espace privé de l'app (rapide, sans autorisation). Décision
   d'Ahmed requise : elle touche les données des utilisateurs actuels qui
   passeraient du GitHub au Play.
2. **Version visée** : 35 → 36 (comportements d'Android 16 à vérifier).
3. **Variante Play** : sans `AppUpdater`, sans `REQUEST_INSTALL_PACKAGES`,
   sans `REQUEST_DELETE_PACKAGES` ni `MANAGE_EXTERNAL_STORAGE`, construite en
   AAB, même nom de paquet et même clé (Play App Signing avec la clé
   existante), pour que les installations GitHub passent au Play sans
   désinstaller.
4. **Déclarations Play** : `USE_EXACT_ALARM` (calendrier : usage permis),
   service `specialUse` (synchro), sécurité des données, politique de
   confidentialité (URL requise), classification du contenu.
5. **Nom de paquet** : `com.ahmedmili.neocalendar` est inscrit dans le compte
   Android Developer Console « Ahmed (Forfait Gratuit) » ; le compte Play
   devra le recevoir (« Transferts de noms de packages ») ou le prouver.

Cette nuit : rien de B n'est construit sans la décision sur le stockage ; le
dossier `docs/PLAY_STORE.md` liste les étapes et ce qui reste à Ahmed.

## Vérification

- Émulateur Pixel_8 (Android 17) : build release local en versionCode 215,
  installé, qui trouve la 1.94.0 publiée (216), la descend, la vérifie et la
  pose **sans appui** une fois l'app quittée ; `dumpsys package` doit dire
  1.94.0 ensuite.
- Autorisation retirée à la main (`appops set … REQUEST_INSTALL_PACKAGES
  deny`) : le bandeau apparaît, le bouton ouvre le bon réglage, la pose
  reprend au retour.
- Lancement à froid mesuré avant / après (protocole
  `2026-10-02-android-lancement-rapide-design.md`) : aucune régression.
