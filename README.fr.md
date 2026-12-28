<a href="README.md"><img src=".github/flags/gb.svg" height="16" alt=""> English</a> · <img src=".github/flags/fr.svg" height="16" alt=""> Français

# Les jeux P-ROC dans Visual Pinball X

[![Discord](https://img.shields.io/badge/Discord-aide%20et%20questions-5865F2?logo=discord&logoColor=white)](https://discord.gg/tjYBHHgaWV)

Depuis 2009, des propriétaires de vrais flippers remplacent leur électronique par une [carte P-ROC](https://www.multimorphic.com/) et réécrivent les règles du jeu sur un ordinateur, en Python. Certains de ces jeux sont célèbres : Cactus Canyon Continued termine la machine que Bally avait laissée inachevée, Judge Dredd a reçu de nouvelles règles et un mode final.

Ce plugin les fait jouer dans Visual Pinball X 10.9, **dans les tables que vous avez déjà, sans toucher à leur script**, sous Windows, Linux et macOS.

[![Cactus Canyon Continued dans Visual Pinball](docs/cactus-canyon-continued.webp)](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#cactus-canyon-continued)

*Cactus Canyon Continued, joué par le plugin. Cliquez pour le film avec le son.*

## Pourquoi

On pouvait déjà jouer à ces jeux dans Visual Pinball, mais seulement sous Windows, avec Python 2.7, une dizaine de vieux installateurs à passer dans le bon ordre, et des tables au script modifié. Python 2 est mort depuis 2020 et ces installateurs ne marchent plus sur un Windows récent : la plupart des joueurs ont abandonné.

Ici, il y a un seul dossier à copier. Le plugin contient son propre Python 3.15 et traduit le Python 2 des jeux pendant leur chargement. Les jeux restent tels que leurs auteurs les ont écrits.

## Installation

1. Il faut Visual Pinball X **10.9**.
2. Téléchargez le fichier de votre système dans les [versions publiées](https://github.com/Le-Syl21/vpx-pyprocgame/releases) et décompressez-le. Vous obtenez un dossier `pyprocgame`.
3. Placez ce dossier dans le dossier `plugins` des préférences de Visual Pinball :

   | Système | Dossier |
   |---|---|
   | Windows | `%AppData%\VPinballX\10.9\plugins` |
   | Linux | `~/.local/share/VPinballX/10.9/plugins` |
   | macOS | `~/Library/Application Support/VPinballX/10.9/plugins` |

4. Lancez une table, appuyez sur **F12** → **Plugins** → **P-ROC games**, cochez **Enable**, puis quittez et relancez la table.

Pas de Python à installer, pas de pilote, rien dans le registre.

## Est-ce sûr ?

Un jeu est un programme, écrit par quelqu'un que vous ne connaissez peut-être pas. Il ne tourne donc pas dans Visual Pinball : chaque jeu a son propre petit programme, que votre système enferme avant de lire la première ligne du jeu.

| Un jeu peut | Un jeu ne peut pas, et le journal dit quand il a essayé |
|---|---|
| lire son dossier et le plugin | lire vos documents, ni rien d'autre |
| faire enregistrer ses réglages, ses scores et ses textes par le plugin, dans son dossier | écrire un fichier lui-même, changer son propre programme, ni laisser un programme ou un script |
| dessiner, jouer des sons, actionner les bobines de la table | utiliser le réseau : rien n'est envoyé, rien n'est téléchargé |
| prendre 256 Mo de mémoire, écrire 1 Mo par minute et, sous Windows et Linux, la moitié des processeurs, toujours après la table | lancer un autre programme, ni rester quand vous quittez la table |

Le verrou est celui du système : AppContainer sous Windows, Landlock et seccomp sous Linux (noyau 5.13 ou plus récent), le bac à sable de macOS. Un jeu n'ouvre aucun fichier en écriture, même dans son dossier : il demande au plugin, qui vérifie le dossier, le nom et la taille, et n'écrit que des fichiers de données, d'une courte liste. Python a un second verrou, qui explique ce qui a été refusé. Le journal de Visual Pinball dit si le jeu est isolé ; si votre système est trop ancien pour cela, il le dit aussi : ne jouez alors qu'aux jeux en qui vous avez confiance.

Avant chaque version, un mauvais jeu essaie sur chaque système de voler un fichier, de lancer une commande, de télécharger, et de remplir la mémoire, le disque ou l'afficheur : voir [`tests/bad-game`](tests/bad-game). Aucun verrou n'est parfait : si vous trouvez une sortie, [ouvrez une issue](https://github.com/Le-Syl21/vpx-pyprocgame/issues).

## Ajouter un jeu à une table

Mettez les fichiers du jeu dans un dossier nommé `pyprocgame`, à côté de la table :

```
Judge Dredd (Bally 1993)/
├── Judge Dredd (Bally 1993).vpx
└── pyprocgame/
    ├── jd2.py
    ├── config/
    └── ...
```

C'est tout. Au prochain lancement de la table, le plugin prend la place de PinMAME pour cette table seulement : les règles, l'afficheur et le son viennent du jeu P-ROC ; les lampes, les batteurs, le fronton (B2S) et les effets DOF suivent. Pour revenir au jeu d'origine, renommez le dossier.

**Pas de score en mode bureau ?** Certaines tables ont un cadre pour les chiffres de la machine d'origine, alors que le jeu P-ROC dessine sur un écran à points. Appuyez sur **F12** → **Display Settings** → **ScoreView Display**, choisissez **Embedded in playfield**, et placez-le où vous voulez.

Si un dossier contient plusieurs tables, utilisez `pyprocgame/<nom du fichier de la table>/` pour chacune.

## Les jeux

| | |
|---|---|
| [![JD2 (Judge Dredd)](docs/jd2.webp)](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#jd2) | [![F-14 2.0](docs/f-14-tomcat-2.webp)](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#f-14-tomcat-2) |
| [JD2 (Judge Dredd)](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#jd2) | [F-14 2.0](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#f-14-tomcat-2) |
| [![Whirlwind V2](docs/whirlwind-v2.webp)](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#whirlwind-v2) | [![Earthshaker Aftershock](docs/earthshaker-aftershock.webp)](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#earthshaker-aftershock) |
| [Whirlwind V2](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#whirlwind-v2) | [Earthshaker Aftershock](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#earthshaker-aftershock) |

Chaque jeu a son film : [**les voir tous ici**](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr). Ils sont enregistrés en direct dans Visual Pinball sur un Mac, avec tous les sons : la bille, les batteurs, et la musique du jeu quand son auteur l'a publiée. C'est un petit programme qui joue, pas très bien.

Les jeux ne sont pas fournis : ils appartiennent à leurs auteurs, qui les publient gratuitement. Téléchargez-les depuis les liens ; [cette page](docs/GAMES.fr.md) dit quoi prendre pour chacun. Les tables sont celles de tous les jours, sur les sites habituels.

| Jeu | Auteur | Table | État | Son du jeu | Film |
|---|---|---|---|---|---|
| [Cactus Canyon Continued](https://github.com/CarnyPriest/CCCforVP) | Eric Priepke, version Visual Pinball par CarnyPriest | Cactus Canyon (Bally 1998) | joue | complet | [▶](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#cactus-canyon-continued) |
| [JD2 (Judge Dredd)](https://github.com/clempo2/JD2-pyprocgame) | Clement Pellerin (clempo2), d'après le jeu de Gerry Stellenberg et Adam Preble | Judge Dredd (Bally 1993) | joue | complet | [▶](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#jd2) |
| [le même avec SkeletonGame](https://github.com/clempo2/JD2-SkeletonGame) | Clement Pellerin (clempo2) | Judge Dredd (Bally 1993) | joue | complet |  |
| [Judge Dredd](https://github.com/preble/JD-pyprocgame) | Gerry Stellenberg, Adam Preble | Judge Dredd (Bally 1993) | joue | complet | [▶](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#judge-dredd) |
| [F-14 2.0](https://github.com/Snux/F14-P-ROC) | Mark Sunnucks | F-14 Tomcat (Williams 1987) | joue | musique, voix et bruitages ; 4 bruitages non publiés | [▶](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#f-14-tomcat-2) |
| [Whirlwind V2](https://github.com/mypinballs/whirlwind) | Jim Askey (myPinballs) | Whirlwind (Williams 1990) | joue | non publié | [▶](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#whirlwind-v2) |
| [Earthshaker Aftershock](https://github.com/scottdanesi/earthshaker-aftershock) | Scott Danesi | Earthshaker (Williams 1989) | joue | non publié | [▶](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#earthshaker-aftershock) |
| [Grand Lizard](https://github.com/kneissl/GrandLizard) | kneissl | Grand Lizard (Williams 1986) | joue | musique et bruitages ; 1 bruitage non publié | [▶](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#grand-lizard) |
| [Creature](https://github.com/preble/creature) | Adam Preble | Creature from the Black Lagoon (Bally 1992) | joue ; une première ébauche, avec peu de règles | non publié | [▶](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#creature) |
| [T2 (exemple de SkeletonGame)](https://github.com/mjocean/T2Game) | Michael Ocean | Terminator 2 (Williams 1991) | joue ; un exemple, images aussi non publiées | non publié | [▶](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#terminator-2) |
| [SkeletonProc](https://github.com/horseyhorsey/SkeletonGameVisualPinball10) | horseyhorsey | la sienne, fournie avec | joue ; un exemple | musique et bruitages ; 4 non publiés | [▶](https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#skeletonproc) |

Pas jouables pour l'instant : Iron Man HD, Pin-Bot, The Addams Family, F-14 Second Sortie et les deux Indiana Jones. Leur version publiée est incomplète : il manque des modules entiers, ou une version privée de la bibliothèque. Si vous êtes l'auteur de l'un d'eux, [écrivez-nous](https://github.com/Le-Syl21/vpx-pyprocgame/issues) : le reste est prêt.

« Non publié » veut dire que l'auteur n'a pas mis ces fichiers en ligne, le plus souvent faute d'en avoir les droits. Le plugin les remplace (silence, image noire, police la plus proche) et le jeu continue. Leurs noms sont dans le journal de Visual Pinball. Les bruits de la table (bille, batteurs, bumpers) sont toujours là : ils viennent de Visual Pinball.

## Écrire ou modifier un jeu

Vous pouvez écrire vos règles **directement en Python 3**. Le plugin regarde chaque fichier et reconnaît tout seul sa version : on peut modifier un jeu en Python 2 avec des fichiers en Python 3, un par un.

**L'exemple.** [`examples/snake-byte`](examples/snake-byte) est une petite table avec un jeu complet, en moins de 300 lignes de Python 3 commentées : mode d'attente, trois billes, bille sauvée, lettres à épeler, jackpot, bonus, jusqu'à quatre joueurs. Copiez-le et partez de là.

<a href="https://le-syl21.github.io/vpx-pyprocgame/?lang=fr#snake-byte"><img src="docs/snake-byte.webp" width="480" alt="Snake Byte, la table d'exemple"></a>

*Cliquez pour le film.*

**Les jeux existants, en Python 3.** Chaque jeu auquel vous jouez est aussi laissé en Python 3 lisible, commentaires compris, dans le dossier des préférences de Visual Pinball (celui qui contient `plugins`) :

```
pyprocgame/python3/<nom du jeu>/
```

Prenez-y un fichier, modifiez-le, et mettez-le à la place de l'original dans le dossier `pyprocgame` de la table. Ces fichiers commencent par la ligne `# vpx-pyprocgame: Python 3 syntax, Python 2 behaviour` : elle dit au plugin que les divisions, les textes, etc. doivent continuer à se comporter comme l'auteur l'avait prévu. Gardez-la dans les fichiers que vous tirez d'un ancien jeu ; ne la mettez pas dans ceux que vous écrivez.

**Ce qu'un jeu peut utiliser** : [pyprocgame](http://pyprocgame.pindev.org) et [SkeletonGame](http://mjocean.github.io/PyProcGameHD-SkeletonGame/) sont dans le plugin, avec les modules standards de Python, PyYAML et Pillow. Un jeu qui a son propre dossier `procgame` utilise le sien.

**Les chemins.** Tout ce dont le jeu a besoin est dans son dossier `pyprocgame`, à côté de la table. Partez du dossier de votre fichier : `HERE = os.path.dirname(os.path.abspath(__file__))`, comme dans Snake Byte. Les jeux anciens demandent souvent un chemin de l'ordinateur de leur auteur (`C:\P-ROC\...`, `./games/jd/sound/...`) : le plugin cherche alors le même fichier dans ce dossier, sans rien modifier.

**Le câblage.** Tables et jeux sont en général d'accord, car les deux utilisent les numéros du manuel de la machine. Quand un jeu est câblé autrement, un petit fichier fait la correspondance : voir [`wiring`](wiring/README.md).

**En cas de problème**, les erreurs du jeu sont dans le journal de Visual Pinball (`vpinball.log`), avec la ligne du fichier. Tout ce que dit le jeu est dans son propre journal, `pyprocgame/logs/<nom>.log` dans le dossier des préférences : le plugin l'écrit, à son rythme, et arrête un jeu qui s'emballe. Un jeu n'écrit que des fichiers de données (`.yaml`, `.json`, `.txt`, `.db`...) : si le vôtre a besoin d'une autre sorte, le journal dit `Refused`, prévenez-nous. Lancez Visual Pinball avec la variable d'environnement `PYPROCGAME_TRACE=1` pour voir chaque contact, chaque bobine et chaque son.

## Comment ça marche

| | |
|---|---|
| **Rust, le plugin** | ce qui touche à Visual Pinball : les listes des bobines, des lampes et des afficheurs, les moteurs, le lancement du jeu et ses limites. Il ne croit rien de ce qu'envoie un jeu |
| **Rust, le programme du jeu** | les verrous, et tout ce qui doit être rapide : les contacts et les bobines, l'afficheur, les segments, le mélange des sons, et la conversion de la syntaxe de Python 2 |
| **Python 3** | les règles des jeux, inchangées, et les aspects de Python 2 qui se comportaient autrement |

La conversion a été vérifiée sur tous les jeux P-ROC que nous avons trouvés : 31 projets, 1 642 fichiers, 695 000 lignes. Tous deviennent du Python 3 valide, en moins de deux secondes ; la structure du code a été comparée à ce que lit le vrai Python 2.7. Elle existe aussi en programme séparé : `cargo run --release -p pyprocgame-game --bin py2to3 DOSSIER SORTIE`.

## Compiler

Avec Rust et un [Python 3.15 portable](https://github.com/astral-sh/python-build-standalone) :

```
chemin/vers/python package.py out
```

`tests/vpx.py` joue la table d'exemple dans le vrai Visual Pinball, avec un programme qui appuie sur les touches.

`tests/games.py` télécharge les jeux publiés et les joue sur une table simulée. `tests/isolation.rs` et `tests/attacks.rs` jouent les mauvais jeux. Avant chaque version, tous passent sous Windows, Linux (x64 et ARM) et macOS (Apple Silicon et Intel). Les jeux de la liste ont été joués dans leurs tables, avec leur fronton, sous macOS et Linux.

## Licences

Le plugin est sous licence [GPL 3](LICENSE) ou suivante. pyprocgame (Adam Preble, Gerry Stellenberg) et SkeletonGame (Michael Ocean) sont sous licence MIT : voir [`framework`](framework/README.md). Les jeux ont leurs propres licences.

## Merci

À Adam Preble et Gerry Stellenberg pour pyprocgame et la P-ROC, à Michael Ocean pour SkeletonGame et le premier pont vers Visual Pinball, aux auteurs des jeux, à ceux qui ont fait les tables, et à l'équipe de Visual Pinball pour les plugins.
