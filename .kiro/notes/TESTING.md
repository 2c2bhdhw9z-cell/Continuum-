# What to test, and what to tell me

Last updated 26 December 2026. The newest install is build 261, handed over; its
steps are the first section below. (Written 14 November, history: the build after 246
was the cBoy-timing build, 79 of Alyosha's 133 Advance timing tests inside it, and every link-port, halt and Game Boy test still passing.)
Every older section is history. Do not ask the 192 passes again.
No discs, no swapping discs, no second phone, no online, until they say otherwise. The TV check
is still open.

## Build 261 (26 December 2026): cBoy's leftovers, and the other cores

https://github.com/acefhjl/Continuum-/releases/download/build-261-1d6574b/Continuum-261.ipa
Commit 1d6574b. Checked: 0.8.0 build 261, 41 emulators, the JIT helper, the new cBoy and its settings inside.

For cBoy, pick it first (Settings, Cores). Its Game Boy and Game Boy Color side was rebuilt.

A. Open three or four Game Boy and Game Boy Color games you know and play a few minutes each. They
   start, look and sound right, and run at full speed.
B. Before you install, make a save state in one Game Boy game on cBoy. After installing, load it.
   It carries on where you were.
C. Open a game with a status bar or a moving background (Zelda: Link's Awakening, Pokémon). The bar
   stays still and nothing flickers or tears.

D. Achievements: sign in, open a Game Boy Advance or Game Boy game on cBoy that has easy early ones,
   and earn one. It pops up when it should, and none pop up for nothing.
E. Open Boktai. The clock is right, and changing the sunlight setting changes the sun in the game.
F. Play a busy Advance action game. Sprites may flicker when many share a line, as on the console. If
   you don't like it: ⋯, Core settings, turn the sprite limit off.
G. Play any game for ten minutes with sound. No crackles, and the music doesn't sound wobbly. Then
   turn Steady sound off (Settings, Sound) and say which is better.
H. Listen to an Advance game with voices or drums. They sound cleaner, with less hiss.
I. Printer: in a Game Boy game that prints (Pokémon Yellow's Pokédex, Game Boy Camera), ⋯, Core
   settings, Game Boy Printer, on. Print something. The picture is in Files, Continuum, Game Boy
   Printer.
J. Load an Advance save state from before this install. It carries on where you were.
K. Play an Advance game with lots of rotating or see-through effects (a boss fight, a racing game, the
   F-Zero or Mario Kart kind) for ten minutes. It stays at full speed and the phone doesn't get hotter
   than on mGBA.
L. Loudness: play an Advance game with loud music. ⋯, Core settings, "Advance loudness limit" has Like
   the console, Exact and Off. Say which sounds best, and whether any of them distorts.
M. A Pokémon Gold, Silver or Crystal clock: note the in-game time, close the game, wait, open it. The
   clock moved on by the right amount.
N. Optional: a save state from another emulator (SameBoy, BGB or Emulicious). In the game's save slots,
   Files, Import a state file. Load it on cBoy. The game carries on from there; the music may start
   again at its next note.
O. Optional: an unlicensed cartridge (a Wisdom Tree Bible game, a Sachen 4-in-1). It opens and plays.

The other cores:


1. Open a Master System game and a Game Gear game you know. The picture and sound are right.
2. If you have a Game Gear baseball game (World Series Baseball, The Majors, Nomo's World Series),
   save in it, close it, open it again. The save is there.
3. Load a Master System or Game Gear save state from before the update. It carries on.
4. If you have Radar Scope, Junior King, Donkey King Jr., Up Maguila or Donkey Kong II, open it. It
   plays. In Radar Scope a coloured grid moves behind the ships and the stars twinkle.
5. GameCube, if you have it unlocked: in the game, ⋯, Core settings, Memory card B, pick a size, and
   restart the game. The game sees a second memory card.
6. Atari 7800 on cAtari: play a few minutes of a game you know. The sound effects and the picture are
   right, and it runs at full speed.
7. GameCube with Rumble on: play a game that shakes the controller. The phone or controller shakes,
   and stops when you close the game.
8. Pokémon Mini on cMini: play a game, get a new best score or unlock something, close the game, open
   it again with Restart. What you earned is still there.

## Build 260 (25 December 2026): the big cBoy update

https://github.com/acefhjl/Continuum-/releases/download/build-260-b33ba98/Continuum-260.ipa
Commit b33ba98. Checked: 0.8.0 build 260, 41 emulators, the JIT helper, the new cBoy inside.

Pick cBoy first: Settings, Cores, then the core for Game Boy, Game Boy Color and Game Boy Advance.

1. Open Super Mario Advance 2 (or another Advance game that said its save was corrupt). Save in the
   game, close it, open it again. The save is there.
2. Open an Advance Pokémon game and play a few minutes. It runs at full speed and the music doesn't
   crackle.
3. Open a Game Boy and a Game Boy Color game. The picture and sound are right and it runs smoothly.
   The dot-by-dot "Exact" drawing is now the default.
4. If one is slow or looks wrong: in the game, ⋯, Core settings, Picture drawing, Standard. Note
   whether that fixes it.
5. Save a state, play on, load it. The game goes back to where you saved.

## Earlier: after 246, cBoy's Advance timing (in builds 247 to 258)

cBoy is the app's own Game Boy / Game Boy Color / Game Boy Advance emulator. Nothing here is a
new button to find: it is about Advance games playing the way they do on the real machine, so
these are the games to open and the things to watch. mGBA is still the default for Advance
games, so pick cBoy for each one (Settings, then the game's own emulator choice).

1. A Game Boy Advance game with music (Pokemon Emerald, any Mario Advance): the music plays at
   the right speed and does not crackle or stutter.
2. The same game: sound effects (jumping, coins, menu clicks) come out at the moment the thing
   happens on screen, not a moment late.
3. An Advance game with a lot of movement (F-Zero, Mario Kart): it feels as smooth as mGBA on
   the same game.
4. Any Advance game: press the Home button mid-game and come back. It carries on exactly where
   it was, still playing.
5. An Advance game with a save file (Pokemon): save in the game, close it, open it again, and
   your save is there.
6. A Game Boy Advance link-cable game if you have one (or the two-phone link with a second
   phone when that is allowed again): it still finds its partner.
7. Any Game Boy or Game Boy Color game on cBoy, just to confirm the older systems still play
   exactly as they did on build 246.

## Build 246 (29 October, 5:10 AM): cAtari, cMini, and cheat codes on cGear and cBoy

https://github.com/2c2bhdhw9z-cell/Continuum-/releases/download/build-246-82f6631/Continuum-246.ipa
Commit 82f6631. Checked: 0.8.0 build 246, 41 emulators, cMini and cAtari inside, cBoy's and
cGear's cheat lines in the app. (Build 245 came out without cMini: the check that every emulator
file has all its entry points caught one missing, fixed in 246.) ProSystem stays the 7800's default
and PokeMini the Pokémon Mini's until you've played cAtari and cMini. Not in it: cBoy's Advance
timing work (`tasks/cboy-finish.json` B11).

1. Settings → Cores → Core for Atari 7800 games → cAtari. Open a 7800 game. ✅ It starts straight
   away, with picture and sound; the pad moves, B and A are the two fire buttons.
2. In the game, ⋯ → Core settings... ✅ cAtari's settings are there (TV system, Colours, Smooth
   flicker, the two sound chips, the controllers, the difficulty switches and more).
3. X is Reset, Start pauses, L and R flip the left and right difficulty switches. ✅ Each does that.
4. A game with music on the cartridge (Ballblazer or Commando, if you have them). ✅ The music plays.
5. A light gun game, if you have one (Barnyard Blaster, Alien Brigade, Crossbow, Meltdown): tap the
   screen to shoot. ✅ The shot lands where you tap.
6. Save a state, play on, load it. ✅ Back where you were.
7. A game that needs the XM expansion module, if you have one (Donkey Kong XM, or an FM music demo).
   ✅ It plays, with the module's richer music.
8. Rikki & Vikki, if you have the Steam version. From its folder, import in one go:
   - the .cdf,
   - the .bin beside it,
   - every file in its Music folder (the .smp, .ins and .mus files).
   Open the .cdf in the Library. ✅ It plays with its music.

**cGear cheat codes**

9. Open a Master System or Game Gear game on cGear, then tap **⋯ → Cheats and RAM search...**.
   ✅ The line at the top lists Game Genie, Pro Action Replay and codes like C000:FF.
10. Add a Game Genie or Pro Action Replay code for your copy of that game and turn it on. ✅ It
    does what it says. Turn it off. ✅ The game goes back to normal.

**cBoy cheat codes** (Settings → Cores → pick cBoy for Game Boy, Color or Advance games first)

11. Open a Game Boy or Color game on cBoy, then **⋯ → Cheats and RAM search...**. ✅ The line at the
    top lists GameShark and Game Genie. Add a code for your copy and turn it on. ✅ It works.
12. The same on a Game Boy Advance game (Pokémon FireRed or Emerald are easy: their code lists are
    everywhere). ✅ The line lists GameShark, Action Replay and CodeBreaker, and a code for your exact
    version works, including one that needs a "master code" line first.

**cMini, Continuum's own Pokémon Mini emulator** (Settings → Cores → Core for Pokémon Mini games →
cMini first)

13. Open a Pokémon Mini game. ✅ After a moment of blank screen it starts, with picture and sound.
    The pad, A, B and C (R) work.
14. Play a few minutes. ✅ It runs smoothly at full speed, nothing freezes, sprites and music are
    as on PokeMini.
15. A game that saves (Pokémon Puzzle Collection, Pokémon Party mini, Pokémon Race mini): save in
    the game, close it, open it again. ✅ The save is there. A game you had saved on PokeMini
    before: ✅ that save is there too.
16. Save a state, play on, load it. ✅ Back where you were.
17. Pokémon Pinball mini, if you have it: hit things with the ball. ✅ The phone buzzes and the
    picture shakes, as on PokeMini.
18. Shake the console (L) in a game that uses it (Pokémon Pinball mini's tilt). ✅ The game feels it.
19. In the game, ⋯ → Core settings → LCD shades: Analog, 3 shades, 2 shades. ✅ The look changes
    (Analog keeps the real screen's fading). Contrast and Brightness ✅ change it too.
20. Core settings → 60 Hz display on. ✅ The game runs at the same speed as before, not slower.
21. If you have the console's `bios.min` in Continuum's system files: Core settings → Real console
    start-up on, then restart the game. ✅ It starts through the console's own program.

## Build 244 (26 October, 6:20 PM): the Pokémon Box's Items, Gifts, Events, Migration, Showcase
Commit 52b9f7c. Checked: 0.8.0 build 244, 39 emulators, JIT helper, the new tools' text in the app.
Engine tested on save files built from the documented layouts; not yet on the owner's real saves.

## Build 243 (26 October, 3:30 PM): Pokémon Box tools and files, the rest of cGear
Commit 5fabfd2. Checked: 0.8.0 build 243, 39 emulators, JIT helper, the Box's Tools (Team, List,
Dashboard, Arrange, files) in the app, cGear's TV picture, sample rate, Game Gear link and devices in
its dylib. (241 and 242 were steps on the way, not handed over.)

## Build 240 (26 October, 2:15 PM): cGear's Light Phaser, paddle, Sports Pad, two Game Gears
Commit 44f9d1c. Checked: 0.8.0 build 240, 39 emulators, JIT helper, the new cGear settings in its
dylib, bios.gg in the app's install list. Also in it: Korean MSX/Nemesis/Janggun wirings, Region
Auto, the first Master System model, VDPTest 55/55, the start-up screen setting.

## Build 239 (26 October, 12:12 PM): the Pokémon Box, cGear's FM chip and 34 settings
Commit 05718cb. Checked: 0.8.0 build 239, 39 emulators, JIT helper, the Box's strings in the app,
cGear's new settings in its dylib. (237 cancelled, 238 stopped on one Swift main-actor error.)
Box tested only on save files the tests build from the documented layouts, not yet on real saves.

## Build 236 (25 October, 11:35 PM): two Game Boys with two different games
Commit a7a150c. Checked: 0.8.0 build 236, 39 emulators, JIT helper, "Second Game Boy plays" in the app.
The last full rebuild (build-engine.sh lost its per-emulator lines). Owner's steps: on a Game Boy
game's card (opening on cBoy), "Second Game Boy plays" -> another Pokemon game; open it, two screens,
Cable Club trade, "your controls play" switches consoles. Not in it: tonight's cGear work (FM chip,
34 settings), which goes in the next build.

## Build 235 (25 October, 10 PM): cGear in the app, cBoy's Wireless Adapter

https://github.com/2c2bhdhw9z-cell/Continuum-/releases/download/build-235-5cd5592/Continuum-235.ipa
(0.8.0 build 235, 39 emulators: 234's 38 plus cGear, the JIT helper inside.)

1. cGear: Settings → Cores → Core for Master System games → cGear (and Game Gear, SG-1000 if
   you have those). Open a Master System game. ✅ It starts, the picture and sound are there, the
   pad works, Start pauses. Then a Game Gear game. ✅ The small Game Gear screen, in colour.
2. In a cGear game, ⋯ → Core settings... ✅ Its settings are there (Console, Region, Refresh rate,
   Cartridge wiring, sprites, the left column, Game Gear ghosting, volumes, mono, opposite
   directions). Known not yet in: the Japanese FM sound chip, light gun and paddle.
3. Pokémon FireRed, LeafGreen or Emerald on cBoy (Core for Game Boy Advance games → cBoy): it
   should now find a Wireless Adapter (the wireless options in the Pokémon Center). Only a second
   phone can test the actual trading, so that waits.

## Build 234 (25 October, evening): cBoy batch B1 to B8

https://github.com/2c2bhdhw9z-cell/Continuum-/releases/download/build-234-fb4af3b/Continuum-234.ipa
(0.8.0 build 234, 38 emulators, the same list as 233, the JIT helper inside.)

1. Advance games on cBoy (B5): Settings → Cores → Core for Game Boy Advance games → cBoy. Open
   each Advance game you have and play about a minute (title, start a game, some play, sound on).
   ✅ Each looks and sounds right and does not freeze. For any that is wrong: Settings → Technical
   details → Upload a diagnostic file, straight after.
2. Game Boy sound (B2): Core for Game Boy games → cBoy, open Tetris or Pokémon, listen for a minute.
3. Two Game Boys on one phone (B7): open Tetris on cBoy, ⋯ → Core settings... → Link → Two Game Boys
   on this phone → On. Close the game and open it again. ✅ Two screens, one above the other, both
   at the title; the sound is the top one's.
4. Still in Tetris: choose 2 PLAYER on the top one. Then Core settings... → Link → Two Game Boys:
   your controls play → The second console, and choose 2 PLAYER on the bottom one. ✅ Both reach
   Tetris's two-player screen (it only gets there over the cable).
5. Answer: should cBoy become the default for Game Boy games (B9)?

## Next install (after 224): GameCube games kept through a reinstall, built-in JIT

Owner on 224: Animal Crossing gone after deleting the app (the backup never carried GameCube files).
Owner, 25 October: JIT works with StikDebug; wants every JIT way, built in like Manic by default.

1. Sign with the development (JIT) certificate and the Release's get-task-allow.plist, install.
2. Import Animal Crossing once more (+ button). It shows under GameCube.
3. Settings, Technical details: JIT method "Built in"; "Import pairing file" (the StikPair one, the
   same file Manic uses). It says "Pairing file imported".
4. LocalDevVPN on. Open a game: it turns JIT on first (a few seconds; the first time it also
   downloads the developer disk image), then opens. Technical details' JIT line says on; in a
   GameCube game the speed read-out shows a "JIT n%" line.
5. If it fails: the line under "Turn on JIT now" says why. StikDebug still works as a method.
6. On the install after that: Animal Crossing and the pairing file are still there.

## Build 224 (24 October): GameCube, faster processor maths

Owner on 223: the read-out works (five screenshots, written down in HANDOFF.md).

1. GameCube switch on, open Animal Crossing, Speed read-out on (as in 221, step 2).
2. Watch the title screen: screenshot the box once while it is slow.

## Build 223 (24 October): the speed read-out can be switched on (done: it shows)

Owner on 221: no difference felt; Speed read-out would not turn on. 223 pauses the game while Core
settings is open, so its choices respond. Steps as for 221 below. (222 was cancelled.)

## Build 221 (24 October): GameCube speed read-out

Owner on 220: Animal Crossing loads to its title screen; 12-20 fps with sound, ~60 without.

1. GameCube switch on (Settings, ABOUT, tap Version 7 times, switch on). Open Animal Crossing.
2. In the game: the ... button, Core settings..., Speed read-out: On. A dark box with numbers
   shows in the top-left corner of the picture.
3. Screenshot it when the game is slow (music playing), and once when it is fast.

## Build 220 (24 October): GameCube, Animal Crossing past the sound check (done: it loads)

Owner on 219: Animal Crossing started its own code and sat in the sound chip's timing check
(status screen, two screenshots, written down in HANDOFF.md). Fixed in 220.

1. GameCube switch on (Settings, ABOUT, tap Version 7 times, switch on). Open Animal Crossing.
2. Wait about a minute. Either the game shows a picture, or the status screen comes up after 15
   seconds; its numbers now hold still for 5 seconds. Screenshot it once after about a minute.

## Next install (after 212): the turned box, and the bug hunt's fixes

Owner on 212: circled the hero box's side (a flat strip stuck on). He did not want to verify the
bug hunt: "fix them and a new build". Folded console bar left as 212 has it.

1. Home: the big box is a real box turned a little, its side in the cover's own colour, joined
   to the front in one edge.
2. Game Hub, Delete this game: asks first.
3. Auto-save off: a game never goes back to an old spot. Restart the game now (core settings)
   keeps your place even with Pick up where you left off off.
4. Background, Swirl colours: Accent stays Accent after closing the app.
5. Filters (in a game): every slider is kept for that console, not only Brightness.
6. Library By console: fold a console, select, All: only the games you can see.
7. Speed sliders read 1.25x, 1.5x, 1.75x.
8. Delete a game and import it again: no old star, no "Last played", no old core or skin.

## Next install (after 211): the picked console's games, frames that fit the art

Owner on 211 ("You didn't fix it"): picking a console in the Library showed the console picked
BEFORE it, as a folded bar with no games (the console bug he meant). And "boxes don't fit the
art": every card was one near-square frame with the cover shrunk inside, bands round tall NES and
wide SNES boxes.

1. Library: pick Nintendo 3DS, then Game Boy Advance, then Game Gear: each time the games of the
   console just picked show straight away, no folded bar, no other console.
2. Home shelves: each cover's glowing rim goes right round its own art, no dark bands. Tall boxes
   (NES, Mega Drive) are narrower cards, wide boxes (SNES) wider cards, all the same height.
3. Library grid and Favorites: same, each frame the art's own shape; titles in a row line up.
4. Settings, LOOK, Covers, Square covers on: square frames as before.

## Next install (after 209): header, console picker, Settings (owner: console bug not fixed)

Owner on 209: swirl "good enough for now"; delete his video release (done: release and tag gone);
"get rid of that weird crap at the top" (he circled the frosted band behind CONTINUUM); every
Settings card closed, the New ones were not; condense Settings; look for bugs, "one to do with
the console selector and tabs" he would not name.

1. Top of every page: the background runs right up behind the time and CONTINUUM. No band.
   Scroll Home: titles fade out just under the header, never showing through CONTINUUM.
2. Home, SYSTEMS: no console is lit until you pick one. Tap Game Boy Advance: the Library opens
   on Game Boy Advance and Home now lights it too. In the Library, tap All (or tap Game Boy
   Advance again): every game, and Home lights nothing.
3. Library: tick some games (select), then pick another console: select mode ends. Tick games,
   then search: Delete counts and deletes only the ticked games you can still see.
4. Pick a console, then tap search from Home: it looks through every game.
5. Settings: every card closed, the New look's included (Accent, Covers, Background, Light and
   motion; the ring is in Light and motion, the preview in Accent). Open all / Close all work on
   them too. The Current/New choice stays at the top.
6. Settings is shorter: CORES has each emulator's settings (one "Pick an emulator" menu) and the
   TV buttons; Controllers and online play; On-screen controls and haptics; Saves, cheats and
   storage; in the Current look, Dark / Light / System is in the Look card.

## Next install (after 208): the whole screen in swirling colour (owner: "good enough for now")

Owner on build 208's ribbons: "all it is is strips", and on the dark between them: "NO GAPS".
What he wants: the whole background in colour, every colour on screen at once, swirling round
each other, never one colour over the whole screen, never muddy or grey. Simulator film of the
fix (rows: purple accent, his purple-pink-green, gold, Rainbow):
`docs/new-look/simulator-colour-swirl-0e329b6.jpg`. Measured on those films: no dark anywhere,
no grey, each colour 21 to 46% of the screen.

1. Home (and every other page): the whole screen is colour, edge to edge. No dark gaps, no strips.
2. Every colour shows at the same time, and they flow and curl round each other like stirred
   paint. Watch 30 seconds: no colour takes over the whole screen, none disappears.
3. Where colours meet they blend smoothly into each other. No grey, no brown, no muddy patch.
4. Settings → LOOK → Background → Swirl colours: Accent, Rainbow, My own (your two or three).
   Strength (fainter or richer) and Speed (slower or faster) still work.

## Next install (after 207): colour ribbons (rejected: "strips")

Owner on build 207: "maybe only like 50%". The colours took turns covering the whole screen (4
seconds of solid purple, then green over everything) and went muddy grey where they overlapped.
He asked for all the colours on screen at once in tighter, ribbon-like waves with the dark page
between them, swirling round each other, never one colour over the whole screen, never muddy.
Simulator film of the fix (rows: purple accent, his purple-pink-green, gold, Rainbow):
`docs/new-look/simulator-ribbons-1df1a18.jpg`. Measured on those films: every colour on screen
in every frame, dark page 28 to 51% of the screen, no grey.

1. Home (and every other page): soft wavy colour ribbons over the dark page, every colour
   showing at the same time, the dark showing between them. They drift and weave slowly.
2. Watch for 30 seconds: no colour ever covers the whole screen, no colour disappears.
3. Where two ribbons cross, one goes over the other with a thin dark line between: no grey,
   no brown, no muddy patch.
4. Settings → LOOK → Background → Swirl colours: Accent (your colour and its neighbours),
   Rainbow (four colours), My own (your two or three). Each shows exactly those colours as ribbons.
5. Strength (fainter or brighter ribbons) and Speed (slower or faster) still work.

## Next install (after 206): how the colours mix

Owner on build 206: "No." with 8 screenshots of the swirl folding into hard-edged sheets, then a
screen recording of Gemini and Manic (frames: `docs/new-look/reference-video-gemini-manic-frames.png`;
the video is the release named with the 🖕 tag) and: "I want the whole background", "only thing
you need to concern yourself with is how colors mix". Simulator film of the fix:
`docs/new-look/simulator-swirl-197fc83.png`.

1. Every page's background: the colours flow and blend into each other smoothly over the whole
   screen, like Gemini's glow. No hard edges, no folded shapes, ever.
2. Settings → LOOK → Background → Swirl colours: Accent (your colours), Rainbow (every colour in
   turn, like Gemini), My own (two or three you pick). Strength and Speed still work.

## Next install (after 205): swirling colours back, everything switchable

Owner on build 205 (22 October, screenshots in `docs/new-look/build-205-*.jpg`): the background
must be colours that swirl and mix like Gemini and Manic; bring back the light round buttons with
a switch; everything customisable. He circled the box's side (a copied strip of the cover), the
picked console's frame (its count sat on the frame) and CONTINUUM over a scrolled title.

1. Settings → LOOK → New. Behind every page: your accent colours swirling and mixing slowly,
   smooth, no blotches. Settings → LOOK → Background: Swirl / Glow / Plain; Swirl colours Accent
   or My own (two or three colours); Strength; Speed; Moving off holds it still.
2. Play / Resume and the picked console and chips have a light running round them. Settings →
   LOOK → Light and motion: Light round buttons off removes it; Light speed changes it.
3. Light and motion: Glow behind the box off, and Box art floats off, each do just that.
4. The big box art's right side is one plain darker colour, no copy of the cover.
5. The picked console in SYSTEMS (and in the Library) has its number inside its frame.
6. Scroll Home: the game name slides under CONTINUUM blurred away, never showing through it.
7. Then everything in the list below.

## Next install (after 204): the New look redone to the mockup, on every screen

The owner said builds 197 to 204 were not how he wanted the New look (22 October) and sent his
mockup again (`docs/new-look/mockup-home.jpg`). The lists for 196 to 204 are gone: that look was
replaced. Settings → LOOK → New for 1 to 11.

1. Home looks like the mockup: CONTINUUM and its ring top left; search, + and person as round
   glass buttons top right. With a controller connected, a small controller mark sits under them.
2. The top of Home: LAST PLAYED (RECENTLY ADDED until something is played), the big title, the
   console, emulator and play time, and the box standing on the right with gold light behind it,
   floating gently. Resume (or Play) and Game Hub under it. No box or card round it.
3. SYSTEMS: one dark tray of console photos, each with its count and its name in capitals
   (GAME BOY COLOR, SUPER NINTENDO). The last played console has a gold frame that glows softly.
   Tap one: the Library opens on it. View all opens the whole Library.
4. Jump Back In: covers with a bright edge in the console's colour, the name and "Last played:
   2d ago" under each.
5. Tab bar: floating glass; the picked tab's icon and word are gold, with no shape behind it. A
   tap just beside or under the bar does not start a game.
6. The background: dark, with a soft gold light at the top that slowly drifts and breathes, and a
   faint one moving along the bottom. No coloured blobs. Settings → LOOK → Background → Moving
   glow off holds it still.
7. Empty Home (no games): WELCOME, "Nothing to play yet", one short line, a gold Import games
   button. No sparkle and no glass box.
8. Every screen is dark and gold, not grey lists with blue buttons: + held → Other sources; a
   game's Game Hub (its blocks are glass cards with gold icons); Settings → Controllers; the
   skins list; in a game, the pause menu's Save slots, Cheats, Skin, All functions, Controllers
   and Online play; Done buttons and pop-up questions are gold too.
9. In a game: the gold pause button, then Resume: the game always carries on. Pause again and pick
   Save slots (or Cheats, Skin): the game stays paused behind it and carries on when it closes.
10. Settings → Save states → "Pick up where you left off" off: Home and the Game Hub say Play, not
    Resume.
11. Settings → LOOK colours still work (accent, cover glow, ring, background, reset) and nothing
    jumps while you drag in the colour picker.
12. Settings → LOOK → Current: everything looks and works exactly as before.

## Build 191 (17 October): covers and the library

**Owner's results on build 192 (17 October, 9:35 PM Eastern). Do not ask these again.**
One phone only. Their words: "1-20 good", meaning the evening list, not the numbers printed
under this heading. Mapped:

- **Passed:** Home's top is back like it was before 191. The cover fills the top behind the
  name, and the name and Play stay on the screen (this was the failure from the morning; the
  fix shipped in 192). The six icons they had circled — Dotmatrix, Mark, Chrome, Violet,
  Spectrum and Cyan — are whole, centred, nothing cut off, no frame or square inside the tile.
- **Passed (this heading's checks):** 1 (the restored top, not the tall cover-above-the-name
  look 191 shipped), 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13 for a cartridge game, 14, 15, 17 on a
  DS or 3DS game, and 18 (mute with the silent switch, including the line that music from other
  apps can keep playing).
- **Passed (Build 190's checks):** 24, 25 and 26. Default shows the real icon. Knockout, Clay,
  Glow, Badge, Cloud, Ivory, Mint, Graphite and Sand fill their tiles. Clay and Badge were set
  on the home screen and looked right. Spectrum was checked in the icon list with the six, not
  set as the home icon; don't ask that again either.
- **Not tried, on purpose:** check 4 stays dropped (LeafGreen). Check 16 (join discs, next disc)
  was not tried: they have no discs and don't want disc swapping. Check 13's extra disc files
  were not part of it. Check 17 was a DS or 3DS game, not PSP or Dreamcast. Two phones, online,
  and the TV were left for later.

**Owner's results on build 191 (17 October, morning). Do not ask these again:**
- **On a TV through AirPlay (17 October, two photos of the TV):** Pokémon Platinum (DS) and
  Pokémon Sapphire (GBA) look low-resolution and soft, and the picture fills the TV's whole
  width, so it looks stretched sideways. The owner looked for a resolution setting to make it
  look better: these two have none ("Doesn't have resolution"). Recorded only; the owner has not
  asked for a fix. Possible fix if asked: keep each console's shape on the TV and a sharp-pixel
  look for big screens (the DS and GBA draw a small fixed picture, so there is no resolution to
  raise).
  Then (same day): TV scaling Fit "Don't look any better"; the owner wants the whole TV used
  (Fill), and 4K: "I have a 4k tv". Owner: don't go "crazy" on emulators that aren't theirs
  (they'll be replaced). **In build 192 (`fec5b61`):** the TV scene picks the biggest
  mode in `availableModes` instead of `preferredMode` (Apple's iPhone 17 Pro Max specs: up to
  4K HDR over AirPlay mirroring and over USB-C), and logs the modes offered. No core touched.
  Connecting from inside the app: Apple gives apps no way to start screen mirroring; Manic's own
  AirPlay guide uses Control Centre too. A USB-C to HDMI cable needs no mirroring step.
  Phone check next install: play on the TV, send feedback, and the log says "TV mode in use".
  Still open on 17 October evening: they tested 192 on the phone only and left the TV for later.
- **App icons (17 October, two screenshots of Settings, App Icon):** the owner circled
  Dotmatrix, Mark, Chrome, Violet, Spectrum and Cyan and said "Fix." Nothing was said about
  any other icon. **Fixed in build 192 (`5acc8ec`), and passed that evening:** each picture is whole and centred
  with room round it: Cyan's C and controller redrawn from their own measured shapes; Mark's
  glowing C carried round from its own colours with rounded ends, controller grip mirrored;
  Chrome's cut-off top mirrored from the chrome beside it; Violet's nebula fades into space in a
  soft circle, controller kept whole; Spectrum's rainbow is a round pixel C in its own colours
  round the same controller; Dotmatrix's controller centred, the cut-off dot frame dropped.
  Tools: `.kiro/notes/wip/tools/icon-fixes/`. Phone check for the next install: Settings, App
  Icon, those six: nothing cut off at any edge, no frame or square inside the tile.
  **Passed on build 192 (17 October, evening).** Don't ask again.
- **LeafGreen's cover (check 4): the owner says not to worry about it.** It is not a result.
  Drop it: don't ask about it, don't test it, don't change anything for it.
- **Failed: the top of Home** (screenshot, Pokemon Stadium as the featured game): "top isn't like
  it was before now". The big cover sits pushed to the right and cut off, and the game's name and
  the lines under it run off the right edge. Cause (found, not fixed yet, the owner is testing):
  the blurred backdrop behind the hero is never held to the screen's width, so a wide box (N64,
  SNES, and now with the taller hero even square Game Boy boxes) makes the whole top wider than
  the phone. **Fixed on master (`c347ae5`, owner: "fix it ... but don't make a new build"):**
  Home's top is back exactly as it was before build 191 (the cover filling the top behind the
  name, the old height), held to the screen's width so no cover can push it off the edge.
  **Passed on build 192 (17 October, evening).** Don't ask again.

The checks named in the build 192 results above have been on a phone and passed. Don't ask them
again. Still open from this list: check 16 only, and only when they have discs. Build 190's
checks 27 to 33, 36, 38 to 49 and 55 to 63 are in this install too and still waiting. Skip 50 to
54 (that needs a second phone), skip 34, 35 and 37 (passed 18 October), and skip anything about
discs. **If you only have ten minutes, do Build 190's 27 and 28.**

**Covers**

1. Open the app and look at the big cover at the top of **Home**. ✅ The whole box shows, sharp,
   above the game's name, on a soft blurred copy of itself. Nothing is cut off.
2. Scroll **Home**'s shelves. ✅ Every cover is whole, all the same height, each as wide as its own
   box (SNES and N64 boxes wide, Game Boy ones square, NES and Mega Drive tall), and there's no
   system label on the art.
3. Go to **All Games**. ✅ Your games are in a section per console, each with its name and how
   many games it has, and the covers are whole.
4. If you have Pokémon LeafGreen (or FireRed): make sure **Settings → Cover art** lookups are on,
   then look at it in All Games. ✅ It has its cover now.

**All Games by console**

5. Tap a console's name. ✅ The section folds shut. Tap again: it opens.
6. With three or more consoles, look down the right edge of All Games. ✅ There's a strip of short
   console names. Tap one, or slide your finger down it: the list jumps to that console.
7. Tap the button with two crossed arrows at the top of All Games. ✅ A random game starts.
8. Tap the tick-circle button next to it. ✅ Small circles show on the covers and a bar comes up
   above the tabs. Tick two games, tap the **star** on the bar: both are favourites. Tap **Done**.
9. Pick several again, tap the **bin** on the bar, then **Delete**. ✅ Those games are gone. (Use
   games you don't mind losing, or skip this one.)
10. **Settings → Layout → Console order...** Drag a console to the top with its handle and tap
    **Done**. ✅ That console comes first in All Games and on Home's shelves.
11. Tap the layout button at the top right of All Games (or **Settings → Layout → All Games**).
    ✅ It goes By console, then Grid, then List, and Grid and List look like they did, with whole
    covers.

**The game card** (press and hold a game)

12. Tap **Clean start**. ✅ The game starts from the beginning: no cheats, and it doesn't pick up
    where you left off. Close it, open it the normal way: ✅ it carries on from your last auto-save
    as usual.
13. Tap **Share the game**. ✅ The share sheet opens with the game's file (a disc game brings its
    .bin files too). Cancel it.
14. Tap **Copy its link**, then open **Shortcuts**: new shortcut, add **Open URLs**, paste, and
    run it. ✅ Continuum opens straight into that game.
15. Only if you have a patch (a fan translation or hack, a .ips, .bps or .ups file in Files): tap
    **Patch this game...** and pick it. ✅ A line says it's done, and a new copy with the patch's
    name in [brackets] is in your library. The original is still there, unchanged.
16. Only if you have a game on several discs (PS1, Saturn, Sega CD...): on disc 1's card tap **Join
    it with its other discs...**. ✅ Its discs are ticked; tap **Make it one game**: the discs
    become one game in the library. Play it and use **⋯ → Next disc**.
17. Open a PSP, DS, 3DS or Dreamcast game once, close it, then press and hold it. ✅ There's a
    **Console language for this game** menu. Pick another language and open the game: ✅ the
    game's own menus are in that language. If one of those systems shows no menu, say which.

**Sound**

18. **Settings → Sound → Mute games with the silent switch** on. Put your iPhone on silent and
    play a game. ✅ No sound. Take it off silent: ✅ sound is back. Turn the setting off again:
    ✅ games play out loud even on silent, as before.

## Build 190 (16 October): the new install, after 185

For the next install. Nothing here has been on a phone yet, and nothing here repeats a check you
already passed. Delete the old app first, as always. The lists further down, "Next install (after
181)" and "Night batch (13 October)", are still waiting too: they're in this install as well.
Skip anything you don't have the game or the gear for. **If you only have ten minutes, do 1, 2
and 3.**

**Owner's results on build 190 (16 October, by 6:20 PM Eastern), plus build 192 (17 and 18 October). Do not ask these again:**
- **Passed: 1 to 26, and 34, 35 and 37.** 1 to 23 on build 190 (the Home screen, light mode and
  the shorter text). The owner's words: "1-23 fine for now". 24, 25 and 26 on build 192 (the app
  icons, including Clay and Badge set on the home screen). On 18 October at 9:20 AM, about the
  cBoy lines "colouring old black-and-white games" and "the experimental picture mode", the
  owner said "Works." That is checks 34 and 35 (colour like a Game Boy Color) and 37 (Exact
  picture). Don't ask those again. 27 to 33, 36, and 38 onward are not reported yet.

**Start here: the Home screen you asked for**

1. Open the app and scroll down **Home**. ✅ The covers slide under the four tabs at the bottom and
   show through them, and the "● 80 games ^" line that sat above the tabs is gone.
2. **Settings → Layout → Game card size → Extra small**, then go to **All Games**. ✅ About twice as
   many covers fit in a row (6 instead of 3), and the names under them are small but readable.
3. **Settings → Appearance → Light**. ✅ The whole app turns light straight away, with dark writing
   that's easy to read.

**The rest of the Home screen**

4. Scroll all the way to the end of Home, All Games, Favorites and Settings. ✅ The last row comes up
   fully clear of the tabs.
5. With Extra small still on, go to **Home**. ✅ The covers in every row are smaller too, so more
   rows fit. The big cover at the top is the same as before.
6. Star a game and look at it on **Extra small**. ✅ The little star and the system name on the
   cover don't overlap.
7. Try **Small**, then **Large**, then **Medium**. ✅ Each one shows right away (4 in a row, then
   2), and Medium looks like it always did.
8. **Settings → Storage**. ✅ The first line says how many games you have, like "80 games in your
   library".
9. Tap **+** and add a game. ✅ A little message pops up just above the tabs ("Added 1 game.") and
   fades by itself after a few seconds. Add another and tap the message: it goes away at once.
10. Tap the little dot at the top right, next to **+**. ✅ The block of small technical text opens
    above the tabs. Tap the dot again to close it.
11. Only if you have one: tap a Sega CD, PC Engine CD or Disk System game before you've put its
    BIOS back. ✅ A short message pops up just above the tabs, naming the file it needs and telling
    you to tap **Install a BIOS from the Continuum folder** in Settings, instead of nothing
    happening.

**Light mode**

12. Still on Light, look at the big cover at the top of Home. ✅ It fades into white, and the
    game's name and **Play** under it are easy to read.
13. Press and hold a game to open its card, then open **Save slots, export and import** from it.
    ✅ Both are light, with dark writing.
14. Start a game. ✅ It's still black around the game, with the same buttons as always.
15. In that game, tap **⋯**, then open **Cheats and RAM search...**, then **Skin...**. ✅ The menu
    and both screens are light.
16. **Settings → Move the on-screen controls**. ✅ The editor stays dark, like the game.
17. Pick **System**, then switch your iPhone between light and dark (open Control Centre, hold the
    brightness slider, tap Dark Mode). ✅ The app switches with it. Pick **Dark** when you're done.

**Shorter text**

18. Scroll down **Settings**. ✅ Every note under a switch or button is one or two short sentences,
    and there's no PSP section.
19. Scroll to **Technical details** at the bottom. ✅ The small grey read-outs from the other
    sections (Cover art, BIOS, Save states, Storage, Sync folder, Online play and the rest) are all
    there, each under its section's name.
20. Press and hold a game to open its card. ✅ The notes under Save states, Cheats and Cover art are
    short and read like a person wrote them.
21. In a game, tap **⋯ → Play online with a second phone** (you don't need a second phone for
    this). ✅ The first time, your iPhone asks about the local network, in one short sentence.
22. On that screen, read the note at the bottom. ✅ Two short sentences.
23. Only if you can spare a backup: **Settings → Sync folder → Restore from a backup**. ✅ When it's
    done, the line under SYNC FOLDER says what came back and to close Continuum and open it again.

**Home screen icons**

24. **Settings → App Icon**. ✅ The **Default** tile shows the real icon, not a letter D.
25. Same screen: look at Knockout, Clay, Glow, Badge, Cloud, Ivory, Mint, Graphite, Sand and
    Spectrum. ✅ Each one fills its whole tile, with no smaller square, white border or shadow
    inside it. (Cyan and Violet look the same as before, on purpose.)
26. Pick **Clay**, then **Badge**, then **Spectrum** (tap OK each time your iPhone asks), and look at
    your home screen after each. ✅ Each is one clean icon that reaches the rounded edge: no silver
    frame on Badge, and the whole rainbow ring on Spectrum.

**SNES on Mesen**

27. **Settings → Cores → Core for SNES games**. ✅ There are two choices, bsnes and Mesen, with
    bsnes picked.
28. Pick **Mesen** and open any SNES game. ✅ It plays at full speed with sound, and the picture is
    the same shape as on bsnes, with no black bars inside it. Say if it feels slower.
29. Still on Mesen, save in the game's own menu (Super Mario World, Zelda), close it and open it
    again. ✅ Your save is there.
30. On Mesen, make a save state, play on a bit, then load it. ✅ You're right back where you saved.
31. On Mesen, tap **⋯ → Cheats and RAM search...**. ✅ The line at the top lists Game Genie and Pro
    Action Replay.
32. Only if you know a code that works on bsnes for that game: add it on Mesen. ✅ It works on
    Mesen too.
33. Switch back to **bsnes** and open the same game. ✅ The save you made on Mesen is there.

**cBoy**

34. **Settings → Cores → Core for Game Boy games → cBoy**. Open Tetris, Pokémon Red or Blue, or
    Super Mario Land, then **⋯ → Core settings… → Picture → Colour for black-and-white games →
    Automatic (like a Game Boy Color)**, and close and reopen the game. ✅ It's in colour, like on a
    real Game Boy Color (Tetris yellow and red, Pokémon Red red and green). Set it back to **Off
    (like a Game Boy)**: grey again.
35. Same setting: pick **Reversed (Right + B)**, then close and reopen the game. ✅ The colours
    change to that scheme.
36. In cBoy's settings (**⋯ → Core settings…**), read **Link cable**. ✅ It says to use Link cable
    to a second phone in a game's ⋯ menu, and every cBoy setting has one short line at most.
37. Same place: **Picture drawing → Exact (experimental)**, and play a few minutes of any Game Boy
    or Color game. ✅ It looks and plays the same as on Standard. If anything looks broken, send a
    screenshot. Then switch back to **Standard**.

**Newer emulators**

38. Open a PSP game. ✅ It plays at the speed it had (the PSP emulator is newer again).
39. Open a 3DS game. ✅ It plays like before (the 3DS emulator is newer again).
40. Only if you have one: open a Dreamcast game. ✅ It plays.

**Sega**

41. **Settings → BIOS**. ✅ The Sega 32X line says it works without a BIOS.
42. Only if you have one: open a 32X game (a `.32x`) with no 32X BIOS files installed. ✅ It starts
    straight away, with no message about missing files, and the picture, sound and buttons work.
43. Only if you have the two 32X BIOS files: put them in the Continuum folder and tap **Install a
    BIOS from the Continuum folder**. ✅ The Sega 32X line says it's using them, and a 32X game
    still starts.
44. Only if you have one: a Mega Drive game that saves to a chip (NBA Jam, Micro Machines 2, Wonder
    Boy in Monster World, Mega Man: The Wily Wars, Brian Lara Cricket, NHLPA Hockey '93). Save in
    the game, close it and open it again. ✅ Your save is still there.
45. Only if you have four controllers: Micro Machines 2 or 96, or Pete Sampras Tennis. ✅ Players 3
    and 4 can join.
46. Only if you have one: a Sega CD game on two or more discs, as an `.m3u` with its discs beside it
    (Night Trap, Slam City). ✅ The **⋯** menu shows **Next disc** and **Insert disc...**, and when the
    game asks for the next disc, tapping **Next disc** carries it on.
47. In that game, make a save state on disc 2, close it, open it again (it starts on disc 1) and
    load that state. ✅ It comes back on disc 2.
48. Only if you have one: any Sega CD game. On the Sega CD's own start screen, open the save memory
    screen. ✅ Besides the console's own memory there's a save cartridge, empty.
49. Copy a save onto that cartridge, close the game and open it again. ✅ The save is still on the
    cartridge.

**Two phones (only if you have a second phone)**

Both phones need this same install.

50. Put Game Boy games on cBoy on both phones (**Settings → Cores → Core for Game Boy games →
    cBoy**) and open a Game Boy game on both. On the first phone tap **⋯ → Link cable to a second
    phone → Wait for the other phone**. On the second, open the same menu and tap the first phone
    under **Nearby**. ✅ Both say "Link cable plugged in".
51. Trade a Pokémon between two copies (Red and Blue if you have them), save in the game on both,
    then close both games and open them again. ✅ The traded Pokémon is still there on both phones.
52. Two copies of Tetris: start a two-player game and play a round. ✅ It plays. Say if it feels
    laggy.
53. While linked, turn Wi-Fi off on one phone. ✅ Within about ten seconds the other phone says
    "Link cable unplugged", and neither game freezes.
54. Leave one phone on mGBA and try to link. ✅ Both say the link cable needs a Game Boy game
    running on cBoy on both phones.

**Arcade (only if you have arcade games, zips like `pacman.zip`)**

55. Open Pac-Man or Ms. Pac-Man. ✅ It plays with sound, and **COIN**, **START** and the stick work.
56. Open Galaxian, Moon Cresta, Scramble or Frogger from the arcade games you have. ✅ It plays with
    sound.
57. In that game, tap **COIN**, then **START**. ✅ The game starts, and the stick and the numbered
    buttons work (button 1 fires in Galaxian and Scramble).
58. In that game, tap **⋯ → Core settings…**. ✅ Its cabinet's own switches are there, like lives,
    extra life, coins and cabinet, in plain words.
59. Only if you have one: an arcade zip of a game it doesn't play yet. ✅ One short line says it
    can't play this one yet and what it plays now. No crash, and no "Which system?".
60. Open Donkey Kong. ✅ It plays with music and sound, the stick only goes four ways, and button
    **1** jumps.
61. Open Donkey Kong Jr. ✅ It plays with music and sound.
62. In Donkey Kong, tap **⋯ → Core settings…**. ✅ Lives, extra life, coins and cabinet are there.
63. In any arcade game, make a save state, play on a bit, then load it. ✅ You're right back where
    you saved.

## This install only

1. **PASSED on build 181 (owner, 12 October).** **Settings** → **Send feedback**, type
   anything → **Send**. ✅ It's addressed to **ContinuumDev2c2b@gmail.com** (in Mail, or at the
   top of the share text).

**Bug the owner found on build 181 (12 October; it was there long before 181):** plain text
files ending in `.md` (README, LICENSE, notes) were imported as Mega Drive games and listed in
All Games, because `.md` is also a Mega Drive file type and the app never looked inside the
file. Being fixed for the next install. It also clears out the ones already in the library, so
the owner doesn't delete them by hand.
2. **Settings** → **Core for Game Boy games** → **cBoy**, and **Core for Game Boy Color games** →
   **cBoy**. Open any Game Boy or Color game (the full Pokémon Yellow is fine). Don't change any of
   cBoy's settings first. ✅ It plays normally.
3. In that game: **⋯** → **Core settings...** → **Picture drawing**. ✅ **Standard** is picked, and
   you can pick **Exact (experimental)** instead.
4. Same page: read the small note under **Start from a boot ROM file**. ✅ It says that without
   the file the game simply starts. It doesn't promise a startup picture.
5. Open a SNES game. ✅ It plays with sound and the buttons work. If it had an auto-save from the
   last install, it starts fresh and says the old one is kept in a slot.
6. If you have Star Fox, Yoshi's Island, Super Mario RPG or Kirby Super Star, play a minute.
   ✅ It doesn't slow down.
7. Open a game you saved from its own menu on the last install (SNES, Mega Drive, Master System,
   Game Gear or NES). ✅ Your save is still there.
8. Open a Mega Drive / Genesis game and play a minute. ✅ It runs smoothly, and A, B and C do what
   they did before.
9. Open a Master System or Game Gear game. ✅ It plays.
10. Only if you have one: a Sega CD or 32X game. ✅ Sega CD plays with the BIOS you already had.
    32X plays, or says it needs 32X_M_BIOS.bin and 32X_S_BIOS.bin. (From the next install a 32X
    game needs no BIOS files: "Next install (after 185)" step 42.)
11. Open an arcade game you already had. ✅ It's still in your library and says "Arcade games
    aren't playable right now. We're building our own arcade emulator." No crash, and no
    "Which system?". (From the next install arcade games play on cArcade, Continuum's own:
    "Next install (after 185)", Arcade.)
12. Only if you have a save file from another app: open the card of a game that already has a
    save → **Save slots, export and import** → **Import a battery save (.srm)** → pick that file.
    ✅ It says your old save is in Files, Continuum, Older copies, and it's there in the Files app.

**Owner's results on build 181 (12 October). Do not ask these again:**
- **Passed:**
  - 1 (feedback email);
  - 2 (cBoy plays Pokémon Yellow);
  - 3 (Picture drawing shows Standard and Exact; the owner saw no difference on Yellow's title screen, which is expected, because the two only differ on rare mid-line tricks);
  - 4 (boot ROM note);
  - 5 (SNES on bsnes);
  - 6 (Yoshi's Island 2 smooth);
  - 8 (Mega Drive on BlastEm);
  - 9 (Game Gear on Gearsystem);
  - 12 (save import keeps the old save in Older copies).
- **Also played fine, no step needed:** Atari 2600 and TurboGrafx-16.
- **Not tested:** 7 (old in-game save carried over: the owner thinks it works, but didn't try it), 10 (no Sega CD or 32X game), 11 (no arcade game). Leave these off the owner's list. They come back only if a tester reports a problem.

Do not retest Home, scrolling, re-import, or fast-forward. Those already passed.

## Next install (after 181)

In build 185, and in the next install too. You delete the app before every install, so the
"Heads up" line about an updated emulator never shows for you (it only shows for someone who
installs over an older copy): skip steps 3 and 4, and the heads-up part of 6 and 9. Skip any part
that needs a save or a state from an older install if you don't have one. Steps 5, 6 and 11 are
the same checks as 38, 39 and 40 of "Next install (after 185)": one answer covers both.

1. Only if README, LICENSE or other notes are in **All Games** when you open the app (after
   deleting the app they won't be, so you can skip this one). ✅ A message pops up just above the
   tabs saying files that aren't games were moved to the Not games folder, and fades after a few
   seconds. They're gone from **All Games**, and they're in the **Files** app → **Continuum** →
   **Not games**.
2. Import again the zip (or the files) you were adding when README and LICENSE got in. ✅ Only
   the games go in (ones you already have are replaced, not doubled), no README or LICENSE shows
   up in **All Games**, and a message pops up just above the tabs: "Added … games. Skipped …
   files that aren't games." (Not sure which one it was? Skip this one.)
3. Open a PSP game you played before. ✅ After a few seconds a line at the top says "Heads up:
   the PSP emulator (PPSSPP) just got an update from the people who make it. If anything seems
   off, send us feedback."
4. Leave that PSP game and open it again. ✅ No heads-up this time.
5. Same PSP game. ✅ It plays at the speed it had, and if it had an auto-save it carries on from
   it.
6. Open a 3DS game. ✅ It plays like before, and the heads-up says older save states can’t load
   on it but your in-game saves are fine. Your in-game save is still there.
7. Open an N64 game. ✅ The picture looks right and it runs like before, and a state you saved on
   181 loads.
8. In a Master System or Game Gear game, load a state you saved on 181. ✅ It loads.
9. Open Kart Fighter. ✅ It plays, and a line says "Mesen couldn’t open this one, so it’s running
   on FCEUmm." (If it’s your first FCEUmm game since the update, the FCEUmm heads-up shows a
   few seconds later. That’s fine.)
10. Only if you have one: open a Famicom Disk System game. ✅ It plays.
11. Only if you have them: open a Dreamcast, SuperGrafx, Amiga, DOS, or Saturn game (Saturn on
    **Beetle Saturn**). ✅ It plays, and a state you saved on 181 loads.

## Night batch (13 October)

In build 185, and in the next install too. Nothing here has been on a phone, and nothing here
repeats a check you have already passed. Skip anything you don't have the game or the gear for. If you only have ten
minutes, do 1, 2 and 3.

**Start here — Game Boy Advance on cBoy**

1. **The big one.** Pick **cBoy** (not mGBA) for Game Boy Advance games, then open any Advance game
   and just play for a couple of minutes. ✅ It plays. Before this, most Advance games came up as a
   black or frozen screen on cBoy, sometimes with the music playing behind it. If any Advance game
   still sits on a blank or frozen screen, tell me which one.
2. In that Advance game: make a save state, play on for a minute, then load the state back.
   ✅ You're back exactly where you were and it keeps playing normally.
3. **This one needs your ears.** Open an Advance game whose music you know well on cBoy (Pokémon,
   Mario, Zelda, Fire Emblem, Golden Sun — not homebrew) with headphones. Listen for a few seconds,
   then, while it's still playing, **⋯ → Core settings… → Sound → Advance music quality** and change
   **Console (as it was)** to **High**. ✅ The same tune, same speed, same loudness, but clean — the
   hiss and grain behind it gone. Nothing at all happening is a fine answer too (that game's music
   engine is laid out an older way and cBoy left it alone on purpose) — just tell me the game. What
   must **not** happen: the music changing speed, going silent, wrong notes, buzzing, or the sound
   effects changing. If any of that happens, put the setting back to **Console (as it was)**, which
   fixes it instantly, and tell me the game. It's off unless you turn it on, so nobody else can be
   affected.

**The rest of cBoy**

4. In an Advance game on cBoy, start a battle or walk through a door. ✅ Where the screen changes it
   breaks into big squares for a moment, instead of just fading or cutting. In a Pokémon game, surf
   out onto the water: the underwater wobble looks chunky, not smooth. If a picture that used to be
   sharp is now chunky all the time, that's this gone wrong — say so and it comes straight out.
5. Open Pokémon Yellow (or any Game Boy game that also has a colour version) on cBoy. ✅ It looks
   the same as always. Then **⋯ → Core settings… → System → Console for games that run on both** →
   **Game Boy**, restart the game: it goes to four shades and your Game Boy palette applies. Set it
   to **Super Game Boy**, restart: a frame appears round the picture. Put it back to **Game Boy
   Color** when you're done.
6. With that Super Game Boy frame on screen, look at the shape of the picture. ✅ It fills the space
   properly — slightly wider than it used to be, not squashed. (It was about 3% too narrow.)
7. Only if you have a game that rumbles through the GameCube's Game Boy Player: in an Advance game
   on cBoy, **System → Advance console → Game Boy Player**. ✅ The game plays normally, and the
   phone buzzes where the game would rumble.
8. Only if you have Pokémon Ruby or Sapphire on cBoy: **System → Advance cartridge clock → Game time
   only**, play a few minutes, close the app for an hour, come back. ✅ In-game time moved by the few
   minutes you played, not by the hour you were away.
9. Have a read down cBoy's settings page with a game running. ✅ There's no **Debug** group of layer
   switches any more, **Picture** ends with "Sprite flicker" and "Advance sprite flicker", and the
   four new System lines read like a person wrote them: "Console for games that run on both",
   "Advance console", "Advance cartridge clock", "Old fan-made game fixes". Tell me if any line
   still reads like documentation.
10. In cBoy's **Sound** settings, change **Output sample rate** to 32768 Hz while a game is playing.
    ✅ The sound carries on exactly as it was, and the app offers **Restart the game now** — tap it
    and the game comes back sounding normal, not fast or crackly.
11. Only if you have one: open an oddball cartridge cBoy can't play (a Tamagotchi game, Net de Get,
    a Momotaro collection) on cBoy. ✅ You get a sentence naming the chip and telling you to use
    mGBA, not "retro_load_game rejected the content".
12. Only if you have Boktai: open it on cBoy with **Sunlight** on **Light sensor**. ✅ It plays in
    half sunlight instead of pitch dark.
13. Only if you have the Game Boy Camera: turn **Allow camera in games** on in the app's settings
    (iOS asks for camera permission the first time — say yes), open it on cBoy and go to **Shoot**.
    ✅ You see what the phone's camera is pointing at, in four shades of grey and speckly, moving as
    you move the phone, and the button keeps the picture you were looking at. If you had photos
    saved in it before, check your old album still opens — the place a photo is written moved, which
    was a bug fix, but it's worth a look. Then turn the switch off and open it again: ✅ Shoot shows
    an even grey and the game still works. Turn it back on afterwards.
14. Open any other cBoy game — Tetris, Pokémon, anything. ✅ The phone does **not** ask for camera
    permission. If it ever does for a game with no camera in it, that's wrong, tell me.
15. Leave a cBoy game that uses the link cable (Pokémon, Tetris) sitting at its trade screen for a
    few minutes with nothing to link to. ✅ The app stays put and isn't killed for using too much
    memory.
16. Play a plain Game Boy game (Tetris, Link's Awakening, a Pokémon) on cBoy for a few minutes, then
    load one of your older save states for it. ✅ It looks, sounds and plays exactly as it did, and
    the old state still loads. This was accuracy work deep inside: if you can see or hear any
    difference at all, something is wrong and I want to know.
17. Keep half an eye out in Game Boy games for a status bar or a text box arriving a frame later
    than it used to. ✅ Nothing looks late. One rule changed for every Game Boy game: the fixed
    panel games use for status bars only starts if it was switched on before the screen got to it,
    which is what a real Game Boy does. It should only look more right — but if something looks
    late, that's this, and it's worth telling me.

**Lines you read in the app**

18. Open any game's card and read the **SAVE STATES** paragraph. ✅ It's two short sentences that
    sound like a person wrote them ("Changing an emulator's settings can stop a state loading. If
    one can't load, it says why."), and it doesn't claim a state needs the same build.
19. **Settings**, and read the notes under **CORES** and **SYNC FOLDER**. ✅ They're short and point
    at buttons that really exist: CORES says to press and hold a game and pick a core on its card,
    and SYNC FOLDER names **Back up to Files** and **Restore from a backup**. After a restore, the
    line under SYNC FOLDER says "Restore finished: 1 skin, ...", not "1 skin(s)".
20. In a 3DS game: **⋯ → Core settings…**. ✅ The option is **Smoother loading**, On or Off, not
    "Shader Compile (Continuum)" or anything about shaders.
21. Only if you have one: open a file that has never opened (a damaged or half-downloaded game).
    ✅ The line says which of three things it is — the file itself, a file it still needs, or this
    phone's graphics — in plain words, with no code in it.
22. Open the NES game that showed 49.8 FPS in Apple's overlay and tap **(i)**. ✅ It says it's
    running as a European copy at 50 frames a second instead of 60, and that nothing is wrong. (That
    was the answer: a European NES game runs at 50. It was never broken.)
23. Only if you have one: open a SNES game with a chip in the cartridge — Super Mario Kart,
    Pilotwings, Top Gear 3000, Mega Man X2, Dungeon Master — without that chip's file installed.
    ✅ It names the exact file it needs and tells you to put it in the Continuum folder and install
    it in Settings, instead of just not starting. (Star Fox, Yoshi's Island and Super Mario RPG
    don't need a file: their chips are emulated.)

**Backup and restore**

24. Only if you can spare a junk backup: **Restore from a backup** with a zip that's damaged or
    didn't finish downloading. ✅ It says so and changes nothing — no save of yours is replaced.
25. Delete a save state (the app keeps it in **Continuum Sync → Deleted** in case you change your
    mind), then **Restore from a backup**. ✅ That copy is still in the Deleted folder afterwards —
    a restore no longer wipes it.
26. **Settings → SYNC FOLDER → Back up to Files**. ✅ While it works, the button reads "Working..."
    and both buttons go dim, so a second backup can't start on top of it.
27. Take a backup, then open that zip anywhere outside Continuum (the **Files** app's own unzip, or
    send it to a computer). ✅ It unzips completely. A backup made by build 180 still restores in the
    app, too.
28. Change your home screen icon, then **Restore from a backup** made when a different icon was set.
    ✅ The tick stays on the icon your phone is really showing, and tapping any icon in the list
    still changes it — including one that already has the tick.

**Emulators and the rest**

29. Only if you have the gear: a 3 or 4 player Mega Drive game, with **⋯ → Core settings… →
    Multitap** set to **Team Player (4 pads)** — or **EA 4-Way Play (4 pads)** for an EA game — and
    the controllers paired. ✅ Players 3 and 4 work. Leave it **Off** for normal games, which is how
    it comes.
30. Type a cheat into a Mega Drive, Sega CD or 32X game (a Game Genie or Pro Action Replay code for
    your exact copy) and turn it on. ✅ The cheat does what it says, and turning it off puts the game
    back. Codes joined with "+" count as one cheat.
31. Only if you have a Symbian / N-Gage game: open it, then pause with **⋯**. ✅ The game stops and
    goes silent instead of carrying on behind the menu. Leave it and open it again: ✅ it starts
    quicker the second time (it's only installed once now).
32. Only if you have a NAS: **Import → Add an SMB share (NAS)**, and type a wrong user name or
    password on purpose. ✅ The message is plain English ("wrong user name or password", "that share
    isn't there", "nothing answered at that address"), with no code or hex in it. Then add it again
    with a port after the address, like `nas.local:1445`. ✅ It uses that port instead of ignoring
    it and going to the usual one.
33. Play a PSP game for about three minutes, then tap **(i)** and read down the activity log.
    ✅ The launch, sync and save lines are still there — they used to get pushed out by PSP frame
    markers after a couple of minutes.
34. Only if you use Amiibo on the 3DS: tap a figure's file in while a 3DS game is waiting for one.
    ✅ It lands within about half a second, as before.
35. Only if you have one: import a Pokémon Gold, Silver or Crystal battery save made in mGBA or
    VisualBoy Advance (the kind with the clock on the end) and open the game. ✅ Your save loads and
    the in-game clock is right, and it's still right after playing and coming back.

If a restore ever stops part-way, it now tells you in that same message where the copies it had
already moved went (**Files** → **Continuum** → **Older copies**). Nothing to set up for it — just
worth knowing it won't leave you guessing.

## Beta tester checklist (short)

For people trying the public beta. Ten minutes, and say what happened at each step.

1. Install the IPA, open the app. It should open to an empty library with no crash.
2. Import one game you own (+ button, or Files). It should appear with a cover or a placeholder.
3. Tap it. Picture, sound and the on-screen buttons should work.
4. Make a save state, quit the game, open it again and load the state.
5. If the game has an in-game save, save, quit and reopen and check it is there.
6. Turn the phone sideways and back. The controls should rearrange.
7. Settings → About: check the version, and that Open-source credits opens.
8. If anything goes wrong: Settings → Send feedback, with a screenshot.

This file has two halves. **The list right below is the one to work through.** Everything in it
is built and no phone has confirmed it yet, unless a line says it passed. Further down is a record
of what already works, kept only so a new build that breaks an old thing gets noticed.

**How to report:** say the test number and what happened. If something goes wrong, a screenshot of
the whole screen is the best thing you can send. The line of small text near the top of the player
is the app's only "error log", so it usually explains the problem.

**Confirmed on your phone recently (no need to test again):** the **+** button opens Files
(build 119), the **⋯** menu in a game opens (119), TV/AirPlay picture is sharper (119), turning to
landscape with no skin no longer freezes (120), the layout editor, the system pickers and a DS game.
On 5 October with build 122: the eye button that hides the top bar (and that it remembers), a
paused game staying paused after leaving the app, a 3DS skin sideways with nothing on the picture,
importing several skins at once, the tidier small text, changing a 3DS "restart" setting without a
crash, fast forward at 2x, the CRT filter, taking a cover from the game, and Save to the next free
slot. On 5 October with build 125: save slot pictures, save and load on 14 systems, exporting and
importing a state file, the Apple overlay switch, restarting from Core settings, cover lookups off,
the RetroAchievements login button, paste, Open in, zip files, and games on Game Boy,
TurboGrafx-16, Atari 2600, Jaguar and Pokemon Mini. Also on build 125: the sharper cover from the
game, battery saves, renaming, saving over and deleting slots, export and import on a non-3DS game,
the keyboard, tilt and shake, 3x, 4x and slow motion, a RetroAchievements unlock banner, haptics
and rumble, hiding the pad with a controller, the LCD grid and dot matrix filters, palette and
rotate, swap screens and the six layouts, and the game on a TV. On build 126: 3DS saves load, an
imported save keeps its picture, the small text and (i) with a skin, and typing a cheat code inside
a game. On 9 October with build 144: Home stays readable after you scroll past the big cover,
Home and All Games scroll fine, importing a game you already have keeps it and it still opens,
fast-forward lets go after Control Centre, and the (i) line names the phone. Do not ask those again.

---

# The list: what still needs testing

## R. Bug-hunt build after 164 (new, built, untested)

| # | Test | Pass if |
|---|------|---------|
| R1 | Play a game with in-game saves, save in-game, wait 30 s, force-quit the app, reopen | The in-game save is there |
| R2 | PSP: open a game with an auto-save, leave within 5 s while the screen is black, reopen | The auto-save still resumes your progress |
| R3 | Settings > SYNC FOLDER > Back up to Files with a PSP, 3DS, Dreamcast and Saturn save present | The backup has `CoreSaves/PSP/SAVEDATA`, `CoreSaves/Azahar/...`, `CoreSaves/dc/vmu_save_A1.bin`, `Battery/<game>.bkr` |
| R4 | Import a Dreamcast `.vmu`/`vmu_save_A1.bin` save, start the game | The game sees the save |
| R5 | Library: scroll to the bottom | The last row is fully above the tab bar |
| R6 | Use a landscape-only skin, turn the phone sideways | The skin fills the screen sideways |
| R7 | Turn a cheat on, delete it while the game runs | The effect stops at once |
| R8 | Join an online game as player 2, leave, play your own game | Your own in-game save is unchanged |
| R9 | PS1 on Beetle PSX HW with no BIOS installed | The game starts (OpenBIOS). Settings → BIOS says "Beetle PSX HW (Vulkan): works without a BIOS"; the full BIOS line is under Technical details → BIOS, and in (i) in the game |
| R10 | Tap Back up to Files | Now the same check as "Night batch" step 26: one answer covers both |

## K. Cleanup batch (12 October, not in a build yet)

| # | Test | Pass if |
|---|------|---------|
| K1 | Open an NES game that has an auto-save from an old build (FCEUmm) | It starts fresh and says your old auto-save is in a slot and loads on FCEUmm; that slot is there |
| K2 | Back up to Files, play a game and save, then Restore from a backup with that file | Your newer save is kept; the older one is in Files, Continuum, Older copies |
| K3 | Delete a game, then Back up to Files again | The game does not come back |
| K4 | Settings → Send feedback on a fresh install | Every part of the form is open, not just Send |
| K5 | cBoy: Core settings → Picture drawing | Standard is picked; Exact (experimental) also plays a game |
| K6 | cBoy: play Pokémon Gold, Silver or Crystal, check the time in the game, close it, come back an hour later | The game's clock moved on about an hour |
| K7 | cBoy: a tilt game (Kirby Tilt 'n' Tumble, for example), tilt the phone | The game reacts to the tilt |

## P. After build 158

**P-PSP.** PASSED on build 158: a PSP game opens, no crash. But NFS Most Wanted showed a washed-out
gray ghost picture, then froze on the PUBLIC SERVICE ANNOUNCEMENT screen with loud static, and
Midnight Club LA Remix resumed from its auto-save to a black screen with normal sound.

**P-SYNC2 (build 164).** Settings → **SYNC FOLDER** → **Back up to Files**. Expected: a sync runs, then a Files "save" sheet; pick On My iPhone (or iCloud Drive) and tap Save/Move; the line under SYNC FOLDER says "Last backup: Today at ..." (the full "backup saved as Continuum Backup ... .zip in ..." line is under Technical details → Sync folder). Then **Restore from a backup** and pick that .zip: the picker closes and the restore runs. If anything stalls, send a report: every picker step is in the log.

**P-PSP4 (build 163).** Two fixes in one build. (a) PSP: NFS Most Wanted 5-1-0 and Midnight Club LA Remix from the start, hardware rendering, 1x. Expected: no solid gray screen with two bars/lines on loading screens, no black screen with a lone small triangle after the EA logo, and after Manage Profile → "Continue without saving" a full picture instead of three tiny thumbnails. (b) Settings → **SYNC FOLDER** → **Live folder (advanced)**: pick a folder and tap Open. Expected: the picker closes, the line under SYNC FOLDER says "Live folder: <its name>" and a sync starts. Also try from inside the folder.

**P-PSP3 (build 161).** NFS Most Wanted 5-1-0 from the start, hardware rendering (software rendering OFF). Expected: loading-screen movie plays with a real picture, no buzz, reaches the menu. If it crashes, send the crash report: its body now ends with the last 50 activity lines.

**P-PSP2 (build after 158, new).** 1) Open NFS Most Wanted from the start. Expected: a clean logo
(no gray see-through ghost, no white lines), and it gets past the PSA screen. Say if the static is
still there and if the game reacts to buttons. 2) Open Midnight Club LA Remix with its auto-save.
Expected: about a second of the game's own boot, then the auto-save loads and the picture shows.
3) If a game still looks wrong: **⋯ → Core settings…** and try PPSSPP's own software rendering
option, restart the game, and say whether that one draws.

**P-3DS.** Start a 3DS game, **⋯ → Core settings… → Smoother loading**. Switch it to "Off (may
stutter)", restart the game, run Mario Kart 7: it should hitch like before the fix and nothing
should pop in. Switch it back to "On (may pop in)", restart: smooth, maybe late pop-in.

## Q. Audit fixes (build after 154, new)

**Q1.** Settings → On-screen controls → Reset every system's controls and skins: it should ask
first. Tap Cancel and check your skins are still there.
**Q2.** Open the app with Wi-Fi and data off, then turn them on and start a game: achievements
should log in by themselves (only if you use RetroAchievements).
**Q3.** Open a Flash or J2ME game and pause straight away while it loads: it should stay silent.

## N. NES on Mesen (build 153). N1 and N2 PASSED on the phone (142/146, save states work)

**N1. AccuracyCoin on Mesen.** Import `AccuracyCoin.nes` (github.com/100thCoin/AccuracyCoin).
Tap it. It should open on Mesen (the game page or HUD names the core). At the top of the menu
press Start to run every test, wait for the results table, and tell me the **TESTS PASSED** number
(and "Tests skipped" if shown). FCEUmm scored 86/146 with 7 skipped on your phone; Mesen scored
142/146 on the box.

**N2. A normal NES game on Mesen.** Play any NES game for a minute: picture, sound, controls.
If it has a battery save (Zelda, for example), save in-game, quit, reopen and check it is there.
Make a save state and load it.

**N3. Fallback.** Settings → NES core → FCEUmm, open a game, check it still plays. Switch back.

## S. Symbian / N-Gage (build after 150, new)

**S1. A Symbian game boots.** You need two things the app does not include:
- **Firmware:** a Symbian device dump, a `.rom` file (plus its `.rpkg` if you have one), or a
  `.vpl` with its `.fpsx`/`.rofs` files. An N-Gage or S60v1/v2 phone dump is the best first try.
  Put it in the Continuum folder under **system/continuum-symbian/firmware/** (Files app or Wi-Fi
  transfer). Leave the folder named exactly that.
- **A game:** an N-Gage `.n-gage` file, or a `.sis`/`.sisx` installer. Import it like any game.
1. Check **Settings** lists the Symbian core (Continuum Symbian). If it says missing, it did not
   compile on this build: tell me that and stop.
2. Tap the game. The first start unpacks files and installs the firmware, so give it a minute.
3. ✅ Good: the phone's screen appears and the game starts by itself, or you land on the phone's
   menu. D-pad moves, **OK** is the centre key, **LSK**/**RSK** are the soft keys.
4. Tell me which of these you got: an error message (copy its words), a black screen, the phone
   menu, or the game. Also: is there sound, and roughly how fast does it run.

## A. Older builds, not confirmed yet

Mostly tests from builds 129 to 144 that no phone has confirmed. Build 144's Home, scrolling,
re-import, fast-forward and (i) checks passed on 9 October (they're in the confirmed list near
the top), so don't ask them again. Also still unconfirmed from 144: rewind letting go when
Control Centre takes the touch, and the skin-list protections (one bad skin, a nonsense console
name), which aren't something to set up.

### Since build 144

**A8. Covers stop flashing**
1. Scroll a long way down All Games, then scroll back up over covers you already passed.
2. ✅ Good: covers are just THERE. No coloured placeholder for a moment, no fade-in.
3. ❌ A cover the app has never fetched before still fades in once, which is correct. The bug was
   covers it already had doing it again.

**A9. The report names your phone**
1. **Settings** → **Send feedback** → look at the lines at the bottom.
2. ✅ Good: it says something like **iPhone 17 Pro Max (iPhone18,2)** instead of just iPhone18,2.
   The part number stays on purpose — it is what decides the JIT rules.

### Build 142

**A10. The icon**
1. Install build 142 and look at your home screen.
2. ✅ Good: your icon is there — the C with the gamepad and CONTINUUM under it — and the corners
   look like every other app's corners.
3. ❌ Look hard at the CORNERS. If you can see a second, narrower rounded edge inside the normal
   one, with a dark sliver between them, tell me: that means I trimmed the wrong amount.
4. ✅ It should also show in the **Settings** app's list and in Search.

### Deleting the app stops losing everything

**In the next install (the cleanup):** the app ASKS you about a backup the first time you
have games in it, instead of hiding it in Settings. Each yes saves one backup file; it is not
automatic after that.

**O1. It asks on its own**
1. Install a build with this in it and import a game.
2. ✅ Good: Continuum asks "Save a backup file now?" by itself, without you going looking.
3. Tap **Back up without games** and save the file anywhere in Files. ✅ The file is there.
4. ✅ It doesn't ask again the same week. (A week later, after you've saved in a game, it asks
   once more.) **Back up to Files** in Settings still works any time.

**M1. Set it up once**
1. **Settings** → **SYNC FOLDER** → **Live folder (advanced)**. Pick anywhere in Files — iCloud Drive,
   Google Drive, Dropbox. It makes a "Continuum Sync" folder inside whatever you pick.
2. If you want your games backed up too, turn on **Back up the games too**. Leave it off if you are
   short on cloud space — it can be tens of gigabytes.
3. Tap **Sync now** and wait until it stops saying "Syncing..." and reads **Sync now** again.

**M2. The real test: delete it and put it back**
1. Star a couple of games, import a skin, then **Sync now**.
2. Delete Continuum the way you normally do, install the new build, and choose the same folder.
3. Tap **Sync now**, then **close Continuum fully and open it again** (skins and settings only load
   at launch).
4. ✅ Good: your save states, battery saves, cheats, settings, cover choices, manuals, **starred
   games** and **imported skins** are all back. With the games switch on, the games are back too.
5. ❌ Tell me anything that did NOT come back.

**M3. BIOS files are not copied**
1. If you have BIOS files in the Continuum folder, look in your cloud folder's "Continuum Sync"
   after a sync with the games switch on.
2. ✅ Good: your games are there, and no BIOS file is. Disc games should have their `.bin`/track
   files beside the `.cue`, or they would not load when restored.

### Build 141

**L1. All your games show in Recently added**
1. Import a big batch of games at once (the more the better).
2. ✅ Good: **Recently added** on Home shows **all of them**, not 18. The count beside the title
   should match what you actually imported.
3. ✅ Good: the newest ones are at the FRONT of the shelf, in the order they imported — not in
   alphabetical order, and not buried behind games you added days ago.
4. ✅ The big featured game at the top should be one you just added.

**L2. Scrolling**
1. On Home, scroll up and down through the shelves a few times, then scroll a long shelf sideways.
2. ✅ Good: it should feel smoother than build 138, and should NOT get worse the longer you scroll
   or the more games you have. Scrolling back to covers you already passed should be instant.
3. Tell me if it is better, the same, or worse — "the same" is a useful answer here.

**L3. The artwork should look BETTER, not worse**
1. Look at the covers on Home, the big featured one especially, and open a game's card.
2. ✅ Good: covers look as sharp or sharper than before, particularly the big featured one.
3. ❌ If anything looks blurrier or softer than build 138, tell me straight away — nothing in this
   build shrinks artwork, so that would mean I got something wrong.

### Build 140

**J3. The JIT line says what to do about it now**
1. **Settings** → **TECHNICAL DETAILS** → the **JIT** row.
2. ✅ Good: it says this copy wasn't signed for JIT, and then tells you that signing it again with
   the **get-task-allow** file that comes with Continuum would give you the option.
3. ✅ The **Use JIT when it's available** line below should now read "Makes PSP, 3DS, PlayStation,
   N64 and Dreamcast faster" — with **no** "on older iPhones" on the end. The N64 stopped needing
   that in build 138.

**If you want to actually test JIT** (optional, and the only way anyone can — nothing in the JIT
work has ever run on a phone): re-sign the .ipa with the `get-task-allow.entitlements` file that
sits beside it, using a signing app that asks you for an entitlements file, then attach StikDebug.
Your current copy was signed without it, which is why JIT can never switch on for that install.

### Build 133 — J1 PASSED on build 138

**J1. The JIT line** — ✅ **Passed, 7 October, build 138.** The owner's screenshot shows
`Off. The way this copy was signed doesn't allow JIT. That's fine, everything still works, just
slower on the heavy systems.`, the **Use JIT when it's available** switch on, and no
"Turn on JIT with StikDebug" button — which is correct for a copy signed without `get-task-allow`.
That sentence was reworded in build 140 because it named a cause with no action (J3 above). (your phone can't use JIT, so this only checks it says so nicely)
1. **Settings** → scroll to **TECHNICAL DETAILS** at the bottom.
2. ✅ Good: the first row, **JIT**, starts with **Off.** and says why in one plain sentence. Tell
   me the sentence. Under it is a switch, **Use JIT when it's available**: leave it on.
3. ✅ Good: there is no **Turn on JIT with StikDebug** button, because this copy can't use JIT.
   If you DO see one, tell me.

**J2. Nothing got slower**
1. Play Mario Kart 7 for a minute, then a PlayStation game, then a PSP game if you have one, then
   a Dreamcast game if you have one.
2. ✅ Good: each runs the same as it did before. All four of those emulators changed inside for
   JIT, so this is checking that the no-JIT way they actually run on your phone still works.
3. Tap **(i)** while a game is running. ✅ A line starting **JIT:** says it is off and names your
   iPhone and iOS version. Send me a screenshot of that line.

### Build 129

**A1. A cleaner player**
1. Open any game.
2. ✅ Good: no fps line or small text sits on the game. After a save or other action, a short
   message shows at the top for a few seconds, then fades.
3. Tap **(i)** in the top bar. ✅ The fps line and the full technical block show. Tap again to hide.

**A2. A cleaner Settings**
1. Open **Settings**.
2. ✅ Good: **FEEDBACK** is the first card, **TECHNICAL DETAILS** and **ABOUT** (with the version)
   are the last two. The old developer notes about JIT and "step 4" are gone.

**A3. Feedback goes to your email**
1. **Settings** → **Send feedback**, type anything → **Send**.
2. ✅ Good: Mail opens addressed to ContinuumDev2c2b@gmail.com. Send it and check that inbox.

**A4. The 3DS model change** (from build 127)
1. In Mario Kart 7: **⋯** → **Core settings...** → **System Model** → **Original 3DS**.
2. ✅ Good: the game keeps running and **Restart the game now** appears. Tap it: no crash.
3. Set it back to **New 3DS** and restart again.

**A5. Cheats switch off** (from build 127)
1. In the Pokemon game: **⋯** → **Cheats and RAM search...**. A line at the top names the game and
   version. Tell me what it says.
2. Turn both walk-through-walls cheats off. ✅ Good: the game no longer freezes when you move.

### Older: things to notice in passing

**A7. Things to notice in passing** (no need to set up)
- The small text in the player should always read as plain English. If you ever see something like
  `SaveState(reason: "...")` in it, send a screenshot.
- When the app asks **Which system?** for a file, GameCube, Wii and Symbian are no longer offered
  (none of them can run in this build).
- PlayStation with **Beetle PSX HW** selected: a BIOS file whose name is in capitals (for example
  `SCPH1001.BIN`) is now found, and the BIOS line in the small text starts
  `BIOS (mednafen_psx_hw)`, which is Beetle, not the other PlayStation core.
- 3DS (Mario Kart 7), second stutter fix (built, not tried on a phone): install the new IPA.
  Open Mario Kart 7, start a Grand Prix race, and watch the first few seconds after the race
  loads, then go back to a menu and start another race on a new track. Does it still hitch after
  each load, or is it smooth? On a track you have never loaded in this install, a few objects
  may be missing for a moment instead; say if you see that too. Then race the same track a
  second time and say whether that is smoother than the first.
- Jaguar: how fast did the game feel? Full speed, a bit slow, or very slow?

## B. Getting games in

**B5. Unknown disc** — Import a disc file the app cannot identify. ✅ It asks which system once, and
remembers your answer.

**B6. Save files from other emulators** (only if you have one) — Open a game's card → **Save slots,
export and import** → import a save from another emulator (DS `.dsv` or PS1 `.mcr`). Start the
game. ✅ The save is there.

## C. New systems — import one game each, tap it, see if it plays

For each one: ✅ cover shows, its own controls show, the game moves. ❌ Send the small text line.

| # | System | File type | Needs anything extra? |
| --- | --- | --- | --- |
| C2 | Master System | `.sms` | No |
| C3 | SG-1000 | `.sg` | No |
| C6 | Famicom Disk System | `.fds` | `disksys.rom` in the Continuum folder. Getting a message naming that file counts as a pass |
| C7 | WonderSwan | `.ws` / `.wsc` | No |
| C8 | Neo Geo Pocket | `.ngp` / `.ngc` | No |
| C9 | Lynx | `.lnx` | Maybe `lynxboot.img` — the app names it if so |
| C10 | Atari 7800 / 5200 | `.a78` / `.a52` | 5200 may name a BIOS file |
| C11 | Virtual Boy | `.vb` | No |
| C13 | 32X / SuperGrafx | `.32x` / `.sgx` | No. From the next install 32X needs no BIOS (it uses `32X_M_BIOS.bin` and `32X_S_BIOS.bin` only if you have both). SuperGrafx needs nothing |
| C15 | Saturn, Sega CD, PC Engine CD | `.cue` + all `.bin` together | A BIOS. The app names the exact file |
| C17 | C64, Amiga, DOS | DOS as a `.zip` | Amiga may need a Kickstart file. The **Keyboard** button opens a keyboard |
| C18 | DOOM | `.wad` | No |
| C19 | Dreamcast | `.gdi` or `.chd` | Maybe BIOS files. Tell me the speed |
| C20 | PSP | `.cso`, or a PSP `.iso` / `.chd` / `EBOOT.PBP` (it should open as PSP; if it asks, pick PlayStation Portable) | No. Expect it to be slowish |
| C22 | Flash | `.swf` | No. Pad acts as arrows and Space |
| C23 | J2ME (old phone games) | `.jar` | No. Leave and come back: the save should still be there |

## E. Skins and controls

**E1. Skin holes** — 3DS skin (sideways, upright, swapped) and DS skin (both ways) are confirmed. Still to check: a circle pad works as a stick. ✅ The game picture sits inside the skin's screen area, and
on a DS skin both screens are in their own holes. A circle pad works as a stick. If a DS or 3DS
skin shows BOTH screens squashed into the top screen area and nothing in the bottom one, that skin
was imported before build 109: delete it in the skin library and import the same skin file again.
(Older builds only kept the first screen area of a skin, and the app cannot read the original file
again by itself.)

**E2. Manic skins** — Import a `.manicskin`. ✅ Buttons work, press animations show, switches slide,
button sounds play (unless the phone is on silent).

**E3. Skin per game** — Game card → pick a skin. In a game: **⋯** → **Skin...** to switch live.

**E4. Skin buttons that do things** — On a skin or an extra button, try quick save, fast forward,
filters, palette, screenshot, hide controls and quit.

**E5. Extra buttons** — **Settings** → **Move the on-screen controls** → add a button, a turbo
button and an action. ✅ They work in a game.

**E6. Edit a skin** — With a skin imported, use Edit this skin, move a button. ✅ The change shows in
a game.

**E9. Controllers and remapping** — **⋯** → **Controllers and button mapping...**: map one button to
another, make a second profile, switch to it. ✅ The new mapping works.

## F. In-game menu (**⋯**)

**F1. Core settings** — **⋯** → **Core settings...** on a few systems (not just 3DS). Change one;
if it says restart, tap **Restart the game now**. ✅ No crash, and the change shows.

**F4. Next disc** (only if you have a multi-disc PS1 game, as an `.m3u`) — **⋯** → **Next disc**.
✅ The game sees the next disc. (Palette and rotate are confirmed.)

**F6. DS and 3DS extras** — DS: **⋯** → **Close or open the lid**. DS blowing is NOT in the ⋯
menu: it is a round microphone button at the top left of the DS game screen, which you hold down
while the game asks you to blow. 3DS: **⋯** → **HOME button**. PlayStation: **⋯** → **Analog pad**.

**F7. Cheats** — **⋯** → **Cheats and RAM search...**. Import a RetroArch `.cht`, or do a RAM
search (start, lose a life, filter "less", repeat, make cheat). ✅ The cheat holds. New in 122: a
RetroArch `.cht` file for a **Game Boy Advance** game should now work too (it used to change the
wrong part of memory). Worth one try with a GBA cheat file.

## G. Two screens, TV and mouse

**G2. DS touch** — Tap and drag on the lower screen. ✅ The game reacts exactly where you touch.

**G4. Mouse** — Turn on mouse for SNES in Settings, play Mario Paint. ✅ Drag moves, tap clicks.

**G5. 3DS microphone** — Settings → allow microphone, play a 3DS game that listens.

## H. Accounts and cloud

**H3. Sync Folder** — **Settings** → **SYNC FOLDER** → **Live folder (advanced)**, and pick a folder in
iCloud Drive. Save in a game, go back to the library. ✅ **Settings → Technical details → Sync
folder → Last** says files were sent. New in
122: Flash and J2ME saves, PDF manuals, Amiibo files, your "which system is this" answers and saved
servers are synced too.

## Needs a computer or a second phone (skip unless you have one)

**B1. Wi-Fi transfer** (a computer) — Library → hold your finger on **+** → **Other sources (Wi-Fi,
clipboard, servers)** → Wi-Fi transfer. Type the WHOLE address it shows into a computer browser on
the same Wi-Fi, including the short code at the end (for example `http://192.168.1.20:8080/k7m2qx/`),
and upload a game. ✅ The game appears in the library. ✅ The address without the code shows nothing.

**B7. WebDAV server** (a NAS or computer sharing files) — Hold **+** → Other sources → add a server,
browse it, import a game. SMB is the same screen: **Add an SMB share (NAS)**, address
`smb://nas.local`, then the share, then the file. SMB is in build 149, not in 146.

**H1. Online play** (a second phone) — Two phones, same Wi-Fi, same game. **⋯** → **Play online with
a second phone**. Host on one, join from Nearby on the other. ✅ Both say connected. Then on the
second phone, leave online play and join again from Nearby. ✅ The first phone says the other phone
left and is waiting, keeps its game going, and lets the second phone back in.

## Known not working or not built (no need to test)

- Typed cheat codes do nothing on the 3DS, Dreamcast, Atari 2600, Saturn (Yabause), Amiga, C64,
  Lynx, Atari 5200, Virtual Boy, PC Engine CD, Pokemon Mini and arcade: those emulators ignore
  them. The RAM search can still make a cheat where the game's memory can be read. (Mega Drive,
  Sega CD and 32X take typed codes since build 185.)
- Arcade: from the next install, cArcade plays the Pac-Man board, the Galaxian family (Galaxian,
  Moon Cresta, Scramble, Frogger, Amidar and their clones) and Donkey Kong (Donkey Kong, Donkey
  Kong Jr. and their clones). Any other arcade game stays in the library and opens to one line
  saying it can't play it yet.

- SMB (NAS shares) is in build 149. Not tried on a phone yet. WebDAV works.
- GameCube and Wii: not possible without JIT.
- Symbian / N-Gage: see S1. Built, not tried on a phone.
- The iPhone camera and an Amiibo tap are wired into 3DS games in build 149. Not tried on a phone
  yet. Camera: Settings, allow camera, then a 3DS game that starts the camera. Amiibo: import a
  `.bin` dump, start a 3DS game that is looking for a tag, then tap it from the ... menu. A tap
  before the game asks should still land once it asks.
- Online play over the internet needs port 55435 opened on the host's router.
- A WebDAV server that arrives on a second phone through cloud sync has no password there (passwords
  never leave the phone they were typed on). Remove it and add it again on that phone.
- JIT: it's in the app for phones that can switch it on. Yours can't, so there's nothing to test.
  Everything works without it.

---

# Already confirmed

## What is already confirmed working

This app has been run on an iPhone 17 Pro Max and it plays games. The first cores each ran a real
game at 60 fps with 0 dropped frames. The app now carries **32 cores**, so the `cores:` line should
read **32 of 32 declared**. The first cores' results (DS, N64 and 3DS are in the second table):

| System | Game that ran | Core | Frames counted in the screenshot |
| --- | --- | --- | --- |
| NES | Kart Fighter | fceumm | 285 |
| SNES | Super Mario World (U) | the emulator before the licence swap | 466 |
| Game Boy Advance | Pokemon Emerald (USA, Europe) | mgba | 321 |
| Game Boy Color | Pokemon Yellow (UE) | mgba | 1162 |
| Genesis / Mega Drive | Mortal Kombat 3 (USA) | the emulator before the licence swap | 2354 |
| Game Gear | Simpsons: Krusty's Fun House (U) | the emulator before the licence swap | 2188 |
| PlayStation 1 | Crash Bandicoot (USA) | pcsx_rearmed | 2390 |
| PlayStation 1, Beetle | Crash Bandicoot | Beetle PSX HW | about 2900, with `scph1001.bin`, build 98 |

Alongside those: five games imported in one go (`imported 5 of 5`), a PlayStation `.cue` and its
`.bin` imported together and booted with no BIOS on the original core, the Crash Bandicoot row showing the
size of the whole game as `CUE · 602.8 MB · pcsx_rearmed`, and the Library reading
`library: 6 game(s) of 7 file(s) in Documents`, which is correct: the seventh file is that `.bin`
track, and it is deliberately not a row you can tap.

Everything below has since been confirmed on a device as well, in the order it was built:

| Confirmed | Notes from the person testing it |
| --- | --- |
| Sound | Tried on four games |
| Fast forward | Works, and sound stays clean while it runs |
| Volume and mute | Works, including during fast forward |
| Screen fit: Fit, Pixel perfect, Fill | "Changes how it sits" |
| Scaling: Sharp, Smooth | Works; smooth is blurrier, which is what it is |
| Rewind | Works |
| Rewind Off and On | Works |
| Save states | Work, and deleting one works |
| Auto-save and resume | Works |
| Cheats | Work |
| Bluetooth controller | Works |
| Controller and thumbs together | Works, which was the hard part of the input rewrite |
| Library layout, Grid and List | Works |
| Nintendo DS (build 80) | Mario Kart DS and Pokémon SoulSilver, both screens, about 60 fps, 0 dropped |
| Nintendo 64 (build 97) | Smash reached the character select, about 60 fps, no JIT |
| Nintendo 3DS | Mario Kart runs (builds 100 and 101, with a stutter after transitions); Mario Kart 7 on build 122 |
| **+** opens Files (119) | Works |
| The **⋯** menu in a game (119) | Opens |
| Sharper TV/AirPlay picture (119) | Sharper |
| Landscape with no skin (120) | No longer freezes |
| The eye button that hides the top bar (122) | Hides and shows it, and remembers |
| Pause stays paused (122) | A paused game stays paused after leaving the app |
| 3DS skin sideways, both screens (122) | Mario Kart 7 screenshot: both screens in their holes, nothing on the picture |
| Several skins at once (122) | Imported together |
| Tidier small text (122) | The diagnostic text reads tidier |
| 3DS restart setting (122) | Changed without a crash |
| Fast forward 2x (122) | Works |
| CRT filter (122) | Works |
| Cover from the game (122) | Works |
| Save to the next free slot (122) | The slot appears |
| Save slot pictures (125) | A Mario Kart 7 slot shows the game, tall, both screens |
| Save and load (125) | One game each on NES, SNES, Game Boy, GBC, GBA, Game Gear, Mega Drive, PS1, DS, TurboGrafx-16, Atari 2600, N64, Jaguar and Pokemon Mini |
| New systems (125) | Game Boy, TurboGrafx-16, Atari 2600, Jaguar and Pokemon Mini each ran a game |
| Export and import a state file (125) | A 3DS slot went out to Files and came back as a new slot (loading it is the known 3DS bug) |
| Apple performance overlay switch (125) | Works |
| Restart from Core settings (125) | Comes back inside the skin; with auto-save off it starts from the beginning |
| Cover lookups off (125) | Works |
| RetroAchievements login button (125) | Says Logging in..., and a second tap does nothing |
| Paste, Open in, zip (125) | Each one brought the game in |
| Sharper cover from the game (125) | Works |
| Battery saves (125) | An in-game save is still there after leaving and coming back |
| Save slots: rename, save over, delete (125) | All work |
| Export and import on a non-3DS game (125) | The imported slot loads (it has no picture yet) |
| Keyboard, tilt, shake (125) | Work |
| Speeds 3x, 4x and slow motion (125) | Work |
| RetroAchievements (125) | The unlock banner pops up |
| Haptics and rumble (125) | Taps felt, vibration works |
| Hide the pad while a controller is connected (125) | Works |
| Filters: LCD grid and dot matrix (125) | Work |
| Next palette and Rotate picture (125) | Work |
| Swap screens and the six layouts (125) | Work, and touch lands where you tap |
| Game on the TV, TV scaling and TV layout (125) | Work |
| 3DS saves load (126) | Save and load on Mario Kart 7, and the imported slot too |
| Imported save keeps its picture (126) | Shows straight away |
| Small text and (i) with a skin (126) | The message flashes; (i) opens the full block |
| Typing a cheat code in a game (126) | The box is there and takes the code |

Two of those lines are narrower than they sound. Cheats means a code you type, not a search and not a file import. Fast forward is about 4x, not 5x.

Tests 1 to 5 below are a regression check: each says what already passed, and if one fails on a
new build, something that used to work has broken, which is worth telling me straight away.

Before you start, read [README.md](../../README.md) if you have not.

## The single most useful thing you can do

The app has a block of small text: near the top of the player, and in the Library behind the
little dot at the top right, next to **+** (and in Settings → Technical details → Show technical
stuff). That text is the only diagnostic there is. An app installed outside the App
Store has no debugger attached, so there is no log, no crash report I can read, and no way for me
to watch what happened. That text block is it.

So when something does not work:

- **"It did nothing" tells me almost nothing.** It rules out one thing out of about fifteen.
- **The exact text on screen usually tells me the answer immediately.** Every line is worded to
  rule a different cause in or out.

A screenshot of the whole screen is perfect. If you are typing it out instead, the **last line
of status text** is the one that matters most, because it is the most recent thing the app
tried to do.

## Test 1: does the app install and open

**Already passed.** It used to report 5 of 5 declared; it should now say 32 of 32.

**Do this**

1. Install the newest `Continuum-<number>.ipa`.
2. Open it.
3. Tap the little dot at the top right, next to **+**, so the diagnostic block opens, and take a
   screenshot.

**You should see**

- The **Library** (Home, All Games, Favorites and Settings along the bottom), with a **+** button
  that opens Files.
- A little dot at the top right, next to **+**. Tapping it opens the diagnostic block. Its first
  line names the build. Under that there is a status line, a line starting `cores:`, usually a line
  starting `BIOS`, a line about the graphics device, and a line counting frames and fps.
- The status line should say something close to `surface ready - tap + to add a game`.
- The `cores:` line should say **32 of 32 declared**.

**Tell me if it did not work**

- Whether it failed to install, or installed but would not open, or opened and closed again.
- **Which installer you used.** This matters more than it sounds like it should, because
  different installers keep or strip the app's special permissions, and that changes what is
  likely wrong.
- If it opened: the screenshot.
- If the `cores:` line says fewer than 32, send that whole line word for word. It names the
  missing piece, and that means the build is at fault, not your phone.
- If there is no line about the graphics device, say so. That is a specific failure and it is
  useful to know.

## Test 2: does a cartridge game import and play

**Already passed**, on `.nes` with Kart Fighter and on `.gba` with Pokemon Emerald. Both played
at 60 fps with 0 dropped frames.

**Start with a `.nes` or a `.gba` file.** One file, nothing else needed, no extra files and no
BIOS. That keeps the question simple: does emulation work at all? If you start with a
PlayStation game instead and it fails, we will not know whether emulation is broken or whether
it was just the multi-file part.

**Do this**

1. Put a `.nes` or `.gba` file somewhere your phone can reach it, such as Files or iCloud Drive.
2. Open Continuum and tap **+** (it opens Files).
3. Pick the file and tap **Open**.
4. The game should now appear in the Library list.
5. Tap it.
6. Wait a few seconds, then take a screenshot.

**You should see**

- After importing: a row in the Library with the filename, and under it a detail line ending
  with the name of the core it will use. A `.nes` file should say `fceumm`. A `.gba` file should
  say `mgba`.
- After tapping: the status line changes to `running:` followed by the filename and the core.
- **A picture from the game filling the black area behind the text.**
- The bottom line of the text block counting upward: frames rising, fps somewhere near 60, and
  dropped staying at or near 0.

**Tell me if it did not work**

Say which of these it was, because each one points somewhere different:

- The import picker never opened.
- The picker opened but the game did not appear in the list afterwards.
- It appeared in the list, but the detail line named the wrong core, or no core.
- You tapped it and nothing happened at all.
- You tapped it and the status line changed to an error. **Send that line word for word.**
- The frame counter stayed at 0.
- The frame counter went up but the screen stayed black. This one is important and specific, so
  say it plainly if that is what happened: it means the emulator ran and the picture did not
  arrive.
- Sound but no picture, or picture but no sound.

A screenshot covers nearly all of this at once.

## Test 3: the other cartridge systems

**Passed on `.smc`, `.gbc`, `.md`, `.gg` and (build 125) `.gb`. `.sms` is test C2.** Each is the
same routine as Test 2, with a different file.

| File to try | Console | Core it should name | Where it stands |
| --- | --- | --- | --- |
| `.sfc` or `.smc` | SNES | the emulator before the licence swap | Passed on `.smc` with Super Mario World |
| `.gbc` | Game Boy Color | mgba | Passed on `.gbc` with Pokemon Yellow |
| `.md` or `.gen` | Genesis / Mega Drive | the emulator before the licence swap | Passed on `.md` with Mortal Kombat 3 |
| `.gg` | Game Gear | the emulator before the licence swap | Passed on `.gg` with Krusty's Fun House |

**You should see** the same as Test 2 for each one: the right core named in the list, a picture,
and the frame counter climbing.

**Tell me if it did not work**

- Which extensions worked and which did not. A list is fine, for example "nes and gba fine, sms
  black screen, gg not tried".
- For each failure, the status line.
- One case to watch for on Master System, Genesis and Game Gear: all three use the same core, so
  if one of them plays and another shows a scrambled or wrong-looking picture, that is a
  different problem from a black screen. Say which it was.

## Test 4: does a PlayStation game work

**Already passed.** Crash Bandicoot, imported as a `.cue` plus its `.bin` in one go, played with
no BIOS file on the original core. A later run also booted Crash on Beetle with `scph1001.bin`
(build 98, about 60 fps, about 2900 frames). The no-BIOS result is only the older option. The
Beetle frames came from its software renderer; its hardware (Vulkan) renderer has not been seen on
a phone.

It has an extra way to fail that has nothing to do with emulation, so on a fresh build it is
still worth leaving until the cartridge systems work.

**Do this**

1. Find a PlayStation game made of a `.cue` file plus one or more `.bin` files.
2. Tap **+**.
3. In the picker tap **Select**, then tap the `.cue` **and every `.bin`**, then tap **Open**.
   They must go in together, in one import.
4. Tap the `.cue` in the Library.

**You should see**

- The `.cue` in the Library, with a detail line naming `pcsx_rearmed`. The size on that line is
  the whole game, the sheet plus the tracks it names, not the few bytes of the `.cue` itself.
  Crash Bandicoot reads `CUE · 602.8 MB · pcsx_rearmed`.
- The `.bin` files **not** in the list. That is correct and not a bug. They are on disk beside
  the `.cue`, and the emulator reads them itself. Only the `.cue` is something you tap.
- The status line going to `running:` and then a picture.
- A line starting `BIOS (pcsx_rearmed):`. It will probably say `none, HLE fallback`. That is
  fine. It means the emulator is filling in for the missing console startup software itself.
  Some games are fussier than others about that.

**Tell me if it did not work**

- How many files you selected, and whether they went in as one import or several.
- Whether the `.bin` files ended up in the list. They should not be.
- The status line, word for word.
- The `BIOS (pcsx_rearmed):` line as it appears.
- If it got as far as a picture and then froze, say roughly how long it ran for. A game that
  runs for two seconds and stops is a different fault from one that never starts.

## Test 5: the Files app route

**Already passed.** Files dropped into the folder showed up in the Library.

This is an alternative to the import button, and worth confirming separately because it uses a
different path through the app.

**Do this**

1. Open the iPhone **Files** app.
2. Go to **On My iPhone** and find the **Continuum** folder.
3. Copy a game file into it.
4. Open Continuum, or leave and come back to it.

**You should see** the game in the Library list, exactly as if you had imported it.

**Tell me if it did not work**

- Whether the Continuum folder is visible in Files at all. If it is not, that is its own
  problem and worth knowing.
- Whether the file is in the folder but not in the list.

## Reading the diagnostic text

Rough guide to the lines, top to bottom:

| Line | What it is |
| --- | --- |
| First line | Names the build. Confirms you are running what you think you are running. |
| Status line | The most recent thing the app did or tried to do. **This is the line to report.** |
| `cores:` | How many of the emulator cores are actually inside the app. Should be 32 of 32. |
| `BIOS (<emulator>)` | The BIOS file for the running game's system. `none, HLE fallback` is normal on the standard PlayStation emulator; Beetle and some other systems need a real file, and the line names it. |
| `library:` | How many games the app found, and how many files that came from. A PlayStation `.bin` track counts as a file and not as a game, so `6 game(s) of 7 file(s)` is right for six games where one of them is a `.cue` with one track. |
| Graphics line | Describes the graphics device. If this line is missing, drawing never started. |
| `... frames · ... fps · ... dropped` | Whether the emulator is running. 0 frames means it never ran. Frames climbing with a black screen means it ran but the picture did not arrive. |

Two combinations worth recognising, because they send me to completely different places:

- **Frames at 0**: the emulator never started. The problem is loading, not drawing.
- **Frames climbing, screen still black**: the emulator is running fine and the picture is
  getting lost on the way to the screen.

## If you only send me one thing

Send a screenshot of the whole screen at the moment it went wrong, and say which test number you
were on. That is enough to start from almost every time.
