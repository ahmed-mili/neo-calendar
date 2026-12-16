# Fond d'écran personnel depuis un dossier (PC)

Rédigé le 2026-12-16.

## But

Choisir entre les fonds de Neo Calendar et les siens, sans importer les images
une par une : on désigne une fois le dossier qui les contient toutes.

## Décisions

- La ligne « Image de fond » ouvre un menu calqué sur celui de Brave :
  interrupteur « Afficher une image de fond », puis **deux tuiles seulement** :
  « Arrière-plans de Neo Calendar » et « Utiliser votre propre arrière-plan ».
  Ni couleurs unies, ni dégradés.
- Chaque tuile ouvre sa galerie (flèche de retour, croix). Un clic applique tout
  de suite. Luminosité, flou et opacité restent communs à tous les fonds.
- L'interrupteur éteint vaut l'ancien choix « Aucun » ; rallumé, il rend le
  dernier fond, même après un redémarrage.
- Dossier personnel : sous-dossiers compris ; JPG, PNG, WebP, AVIF ; les plus
  récentes d'abord ; liste relue à chaque ouverture.
- Image ou disque absent : fond du thème, le choix est gardé et revient avec
  l'image.
- Galerie intégrée : six photos retirées (whale-tail-cliffs, steep-blue-ridges,
  sunlit-canyon, gapstow-autumn, white-forest-flowers, golden-snow-range), sur
  PC et Android. Elles ne sont plus proposées, mais restent affichées chez qui
  les a déjà choisies.

## Approches

1. **Lire les images sur place** (retenue) : rien n'est dupliqué, un ajout dans
   le dossier apparaît seul.
2. Copier le dossier dans l'app : place doublée, ajouts ratés.
3. Importer image par image comme Brave : écarté, c'est le défaut à éviter.

## Sécurité

L'interface ne fournit jamais de chemin absolu. Rust ouvre le sélecteur, retient
le dossier, et le protocole `neo-wallpaper` ne sert que des images situées sous
ce dossier. Pas de protocole `asset` ouvert à toute l'app.

## Hors périmètre

Le dossier personnel sur Android (lot suivant) ; le changement automatique
d'image ; la synchronisation du dossier entre appareils.
