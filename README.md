# Mosgi Replay

Records your League of Legends games by itself and marks every kill, death and objective,
so you can jump straight to them and save the best parts as clips.

[![A recorded game in Mosgi Replay](docs/images/board.webp)](https://replay.mosgi.org)

See it on [replay.mosgi.org](https://replay.mosgi.org).

- **Recordings** is your match history, with the scoreboard, items and tags such as "Penta kill".
  When its space is full, the oldest recordings are deleted.
- **Highlights** keeps the games and clips you save. Nothing there is deleted for you.
- Pick events, such as every penta, and they are saved as clips after each game.
- Press F8, or a key of your own, during a game to mark a moment.
- **Share** makes a small copy of a clip that you can paste straight into Discord.
- The game, your microphone and every other program you can hear each get their own sound track.
  That includes friends on a call, so let them know.

It waits in the tray, records with your graphics card's video encoder and stays out of the way
while you play.

## Install it

Download the setup file from the [latest release](../../releases/latest). You need 64-bit Windows 10
(version 2004) or later. Windows N also needs the Media Feature Pack, from Optional features.

Windows may warn you because the setup file isn't signed yet. Choose **More info**, then
**Run anyway**.

The app updates itself. It fetches new versions from here, never during a game, and installs them when
you click **Update ready** or the next time it starts. You can turn that off in Settings.

## Your data

Everything stays on your PC. There is no account and nothing is uploaded. The app only goes online to
look for a new version on GitHub, and sends nothing about you or your games. Everything else comes from
the League client, the game and the League folder on your own PC.

Each recording also keeps small files beside the video with what League reports: gold, items and
health through the game, champion select, the match history with every player's name and rank, and
your connection. Passwords, tokens and chat fields are left out. Sharing a clip never includes these
files.

## Build it

You need [Rust](https://rustup.rs) and the Visual Studio Build Tools with the Windows SDK.

1. Get the `.7z` file from the newest `mpv-` release on the [releases page](../../releases) and put
   its `libmpv-2.dll` in a folder called `libs`.
2. Run `cargo run --release`.

To make the setup file, install [Inno Setup 6](https://jrsoftware.org/isinfo.php) and run
`ISCC.exe installer.iss`. It ends up in `target\installer`.

## Licence

Copyright © 2026 the Mosgi Replay authors. GPL 3 or later, see [LICENSE](LICENSE). The licences of
mpv, the fonts and the libraries are in [licenses](licenses).

Mosgi Replay isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or
anyone officially involved in producing or managing Riot Games properties. Riot Games, and all
associated properties are trademarks or registered trademarks of Riot Games, Inc.

Mosgi Replay was created under Riot Games' "Legal Jibber Jabber" policy using assets owned by Riot
Games. Riot Games does not endorse or sponsor this project.
