# Fond d'écran depuis un dossier : plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development.

**Goal:** choisir son fond d'écran dans son propre dossier d'images, depuis un menu à deux tuiles façon Brave.

**Architecture:** Rust choisit, retient et liste le dossier, et sert images et vignettes par le protocole `neo-wallpaper`. Un fond personnel est un `wallpaperId` de la forme `folder:<chemin relatif>`, qui traverse tel quel les préférences, `App.tsx` et `WallpaperRenderLayer`.

**Tech Stack:** Tauri 2, crate `image`, React 17, jest.

**Spec:** `docs/superpowers/specs/2026-12-16-fond-ecran-dossier-design.md`

## Global Constraints

- Rien d'ajouté avant le premier écran ; le lancement reste aussi rapide.
- Libellés par `t()` avec leur entrée française dans `src/ui/i18n.ts`.
- Icônes Lucide. Survol = surface, comme dans les réglages. Pas de défilement horizontal.
- Commits en anglais, impératif, une ligne de 60 caractères au plus, plus la ligne d'attribution.
- Ne jamais tuer un processus par son nom ; seulement le PID lancé. L'app installée d'Ahmed ne doit pas être touchée.

## Review Focus

- Nom de fichier avec espaces, accents, `#`, `%`, `'` ou parenthèses : l'image s'affiche (Tasks 1 et 2).
- Même nom de fichier dans un nouveau dossier : la nouvelle image s'affiche, pas l'ancienne (Task 2).
- Image illisible ou corrompue : sa case reste neutre, la galerie marche (Task 3).
- Dossier immense, ou `C:\` : le parcours s'arrête à ses limites (Task 1).
- Dossier vide ou supprimé : message clair et bouton « Changer de dossier » (Task 3).

### Task 1 : le dossier et le protocole (Rust)

**Files:** Create `apps/windows/src-tauri/src/wallpaper_folder.rs` ; Modify `lib.rs`, `Cargo.toml`.

**Produces:**
- `invoke("wallpaper_folder")` et `invoke("choose_wallpaper_folder", { title })` (titre du sélecteur) rendent `WallpaperFolder | null`, où `WallpaperFolder = { folder: string; images: { path: string; version: string }[] }`. `path` est relatif, séparé par `/`. `null` : aucun dossier choisi (ou choix annulé). Dossier introuvable : `images` vide.
- `invoke("open_wallpaper_folder")` l'ouvre dans l'Explorateur.
- `http://neo-wallpaper.localhost/<encodeURIComponent(path)>` : l'original ; avec `?thumb` : vignette JPEG de 480 px de large au plus.

- [ ] Tests : extensions filtrées ; sous-dossiers compris ; plus récente d'abord ; `..`, chemin absolu et extension étrangère refusés ; décodage de `%C3%A9%23%20` ; limites de parcours ; vignette à la bonne taille.
- [ ] Implémenter, `cargo test`, commit `Serve wallpapers from a personal folder`.

### Task 2 : préférences et catalogue

**Files:** Modify `themes/wallpapers.ts`, `themes/appearancePreferences.ts`, `themes/wallpaperDownload.ts`, `themes/useWallpaperReady.ts` et leurs tests ; Create `themes/wallpaperFolder.ts` ; Modify côté Android `WallpaperCatalog.kt`, `WallpaperPicker.kt`, `AppearanceScreen.kt`, `WallpaperPickerTest.kt`.

**Produces:**
- `type WallpaperId = (typeof WALLPAPER_IDS)[number] | \`folder:${string}\`` ; `isWallpaperId` accepte `folder:` suivi d'un chemin non vide.
- `themes/wallpaperFolder.ts` : `isFolderWallpaper(id)`, `folderWallpaperId(path)`, `folderImageUrl(path)`, `folderThumbUrl(path, version?)`, `bumpFolderEpoch()` (ajoute `?e=<n>` aux originaux après un changement de dossier), et les trois appels `loadWallpaperFolder()`, `chooseWallpaperFolder()`, `openWallpaperFolder()`.
- `getWallpaper("folder:Nature/lac.jpg")` : `label` « lac », `previewStyle: "image"`, sans crédit ; l'URL échappe aussi `'`, `(` et `)`.
- `AppearancePreferences.previousWallpaperId?` : écrit par `setWallpaperId` au passage à `"none"` ; `restoreWallpaperId(preferences)` le rend, à défaut le fond par défaut.
- `WallpaperDefinition.retired?` : `getWallpapersForRuntime` écarte les photos retirées, `getWallpaper` les rend toujours. Même règle en Kotlin (`Wallpaper.retired`).
- `useWallpaperReady` : pour un fond personnel, vrai d'emblée, faux si l'image ne se charge pas, nouvel essai au retour sur la fenêtre (`focus`).

- [ ] Tests pour chaque point, puis code, puis jest et tests Kotlin du module `core`, commit.

### Task 3 : le menu

**Files:** Modify `ThemeWallpaperPicker.tsx`, `SettingsPrimitives.tsx` (`onBack?` et croix), `App.css`, `src/ui/i18n.ts` ; Test `ThemeWallpaperPicker.test.tsx`.

- [ ] Accueil : interrupteur, puis deux tuiles (grande vignette, nom centré dessous, pastille cochée sur l'active).
- [ ] « Arrière-plans de Neo Calendar » : la galerie actuelle avec ses catégories, sans « Aucun ».
- [ ] « Utiliser votre propre arrière-plan » : sans dossier, une tuile « Choisir un dossier » ; avec dossier, son chemin, le nombre d'images, « Changer de dossier », « Ouvrir », puis la grille (`<img loading="lazy">`).
- [ ] Échap et la flèche reviennent à l'accueil ; la croix et le clic dehors ferment.
- [ ] Vérifier dans l'app de dev pilotée (CDP), captures à l'appui, puis commit.
