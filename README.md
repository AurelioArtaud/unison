<div align="center">

# 🎧 Unison

**Listen to the same music, at the same instant, on several phones.**
A YouTube Music player with a shared queue, offline downloads and word-by-word lyrics.

![Android](https://img.shields.io/badge/Android-13%2B-3DDC84?logo=android&logoColor=white)
![Kotlin](https://img.shields.io/badge/Kotlin-2.4-7F52FF?logo=kotlin&logoColor=white)
![Jetpack Compose](https://img.shields.io/badge/Jetpack%20Compose-Material%203-4285F4?logo=jetpackcompose&logoColor=white)
![License](https://img.shields.io/badge/license-GPL--3.0-blue)

</div>

---

## ✨ Features

### 🎵 A full music player
- **YouTube Music inside the app**: search tracks, albums, artists and playlists, browse the home feed and charts. No account needed (except, optionally, for age-restricted tracks).
- **Its own player** (Media3 ExoPlayer): notification, lock screen, headset and Bluetooth controls, background playback, on-device audio cache.
- **Gapless playback**: the next track is prepared while the current one plays, so changing track never cuts the sound.
- **Swipe the artwork** to skip to the next track or go back to the previous one.
- **Add to a playlist from the player**: a "+" button next to the heart adds the current track to a playlist (or a new one) in one tap.
- **A player that grows out of the mini player**: tap the mini player and it expands to full screen; drag it up or down and it follows your finger step by step (also from the top of the lyrics or the queue), then settles on the side you were heading to or flung it.
- **Smooth predictive back** for the player (it lowers as you swipe), the "Together" screen and navigation (the page shrinks and slides away from the edge under your finger, fades out when you let go, and only then does the one below come in; cancelling puts it back with a small spring).
- **Organised settings**: a home page with your profile and one entry per topic (Playback, Audio sources, YouTube account, Downloads and storage, Appearance, About), each showing what is currently chosen.
- **Queue**: play next (or swipe a track to the right), add to queue, reorder, repeat, and an automatic radio that keeps the music going.
- **Shuffle mode** you can switch on and off like repeat: switching it off puts the remaining tracks back in their original order. The state is shared in a session.
- **Sleep timer**: the clock button in the player stops the music after 5 to 60 minutes or any duration you type (up to 12 hours, e.g. 27 min) (the volume fades out over the last 15 seconds) or at the end of the current track. Only when you listen alone: in a shared session a pause would stop everybody, so the button is hidden there and a running timer is cancelled when a session opens.
- **Bass Booster** (Settings > Playback): five levels, applied on the phone with a bass shelf filter and a limiter, so it works on every device and on downloaded tracks.
- **A home made for you**, all computed on the phone from what you actually listen to (a score that adds up plays and halves every week):
  - shortcut tiles: the Mix, then the playlists, albums, artists and lists you play now and often, newest first (they stay put while you are on the screen);
  - "Listen again": albums, playlists and artists you played, plus tracks you started on their own;
  - "For you": tracks close to what you listen to right now;
  - your artists, ordered by how much you play them;
  - "To discover": tracks close to your current favourites and artists similar to them, taken from YouTube Music's "Related" pages, without anything you already know. Generic YouTube Music suggestions only show up while there is no listening history yet.
- **Mix and library search**: one tap plays a shuffle of your favourites, playlists, saved albums and downloads; search finds any track in your library.
- **Search inside a list**: the magnifier at the top of a playlist, album, favourites or history filters its tracks as you type; a tapped result plays the whole list from there.
- **Multi-select**: long-press a track in a list to select several, then play them, play them next, add them to the queue, a playlist or your favourites, download them, or remove them from your playlist.
- **Library on the phone**: favourites, playlists, saved albums, followed artists and listening history. It follows you to a new phone through Android backup and device transfer (downloads, caches and imported sources stay on the old one).

### 🔌 Audio sources
- YouTube Music is the default source. **JioSaavn** is bundled in as a second built-in source (AAC up to 320 kbps, via the Rhythmax API at [saavn.odskyler.com](https://saavn.odskyler.com/)): pick it in Settings > Audio sources and every track plays from Saavn when it's there. You can also add **another source** from the URL of its addon manifest (HTTP `/manifest.json`, `/search`, `/stream/{id}`), pick it, search directly inside it, or remove it. You are responsible for the legality of the content and for the terms of any source you use.
- A track that the chosen source also has (same title, version, artist and duration) plays from the source; otherwise it falls back to YouTube Music (switchable, and never used in data-saver mode).
- Playback starts on YouTube Music right away and switches to the source as soon as it answers, even after a slow first request (a cold server gets up to 20 s in the background instead of blocking playback) — shown as "Augmentation de la qualité" while it happens. The next few tracks in the queue are looked up ahead of time so the switch is already done by the time they play. Never happens in a shared session or in data-saver mode.
- Safe by design: HTTPS only, size and time limits, no private network addresses, no encrypted/DRM or adaptive (HLS/DASH) streams, header allow-list, nothing downloaded from a source is ever executed. A confirmation screen with a health check comes before any source is added.
- Downloads remember their source and format; shared sessions work with source tracks without any protocol change.
- A **quality label** under the track ("Sans perte", "Haute résolution", "Haute qualité", Dolby Atmos) is read from the format that is really decoded and hidden when it is standard.
- **Age-restricted tracks** (Settings > YouTube account): YouTube only serves them to a signed-in adult account. Unison can sign in through [microG RE](https://github.com/MorpheApp/MicroG-RE) (the microG used by Morphe and ReVanced apps), so it never sees your password. The account is used for those tracks only: search, home and every other track stay anonymous, and nothing is added to your YouTube history. The session stays on the phone and is left out of backups.

### 🎤 Word-by-word lyrics
- Word-synced lyrics from Apple Music (through [BetterLyrics](https://better-lyrics.boidu.dev) and LyricsPlus), NetEase and [LRCLIB](https://lrclib.net), all asked at once: the most precise answer wins. YouTube titles are cleaned first ("Official MV", "Radio Edit", "Artist - Title"…).
- Each word lights up as it is sung with a soft edge, lifts slightly, and long notes glow. A playhead that advances every frame keeps the fill smooth. Far lines are blurred, and dots breathe through intros and instrumental breaks.
- Without word timings, the time of each line is spread over its characters, so the karaoke effect is always there.
- Tap a line to jump to it. Lyrics of downloaded tracks work offline.
- A one-line **lyrics strip** above the seek bar follows the song on the artwork page; tap it to open the full lyrics. A new setting reduces animations.

### 📥 Offline listening
- **Download** any track from its menu, or a whole favourites list, playlist or album.
- Downloaded tracks play with no connection at all, airplane mode included, with their artwork and lyrics.
- A small **download badge** marks downloaded tracks everywhere (library, favourites, playlists, history, search, queue, player); a progress ring shows downloads in progress.
- A Downloads screen shows progress, lets you pause, resume and delete, and tells you how much space is used. An option restricts downloads to Wi-Fi.
- Offline, the queue skips tracks that are not downloaded and jumps to the next available one.

### 📱 Your own files
- **The music already on your phone** (Settings > Fichiers du téléphone, or Library > Mes fichiers): tick the folders that hold your music (MP3, M4A, FLAC, OGG, WAV…). A folder includes its subfolders, and you can untick one subfolder inside a ticked folder. Asks for the "Music and audio" permission.
- **Remove the tracks you don't care about** from Mes fichiers ("⋮" > Retirer de Mes fichiers, or long-press to pick several). The files are never deleted from the phone, the choice survives rescans, playlists that already contain them keep playing them, and one button brings them all back.
- The files are played where they are, nothing is copied. Files added to those folders later show up on their own, and deleted ones disappear.
- Title, artist, album and cover are read from the file's tags; without tags, an "Artist - Title" file name does the job.
- **Missing info filled in from YouTube Music** (on by default): when a file has no cover, artist or album and the same recording is found (same title, artist and duration), the missing fields are filled in. What the file says is never replaced.
- They behave like any other track (queue, favourites, playlists, Mix, library search, lyrics) and play with no connection.
- A track is recognised by the start of its content, so moving or renaming a file keeps it in your favourites and playlists.
- In a shared session, the audio files are not sent to the others: everyone plays the matching track from YouTube Music. If there is none, only the phone that has the file can play it.

### 🎁 Wrapped
- **A Wrapped every month**, ready on the 1st of the next month, and **a full-year Wrapped in early January**. The current month and year are available as a preview. A banner on the home screen announces a new one.
- Told as full-screen **stories** (tap to move, hold to pause, they advance on their own): minutes listened, top artist, top artists and tracks, your hours and favourite weekday, new artists discovered, your best month (year only) and your listener profile, with animated backgrounds, count-ups, staggered reveals, spinning rings, growing charts and confetti ("Reduce animations" turns them off).
- **Share a quiz with other Unison users**: "Challenge my friends" sends a `unison://wrapped?d=…` link (a few hundred characters, everything is inside it, no server) that opens a quiz about your listening in their Unison: who is the top artist, the top track, when do you listen, how many minutes… with a score at the end.
- Computed on the phone from a log of each play (`wrapped.db`, included in Android backup). Listening time is estimated: a track skipped early only counts for the time it was played. Plays made before this version are not in the log.

### 🔁 Import your library
- Import a **CSV export** from another service (for example from [TuneMyMusic](https://www.tunemymusic.com), Deezer format included) from Settings or the Library.
- Liked tracks go to your favourites, each playlist becomes a Unison playlist, artists become follows.
- Tracks are matched through YouTube Music search. A final report lists what was imported, what was not found (with a manual search) and what was skipped. An interrupted import can be resumed.

### ⭐ Followed artists
- Follow artists from their page or through an import.
- Your artists show up on the home screen with their latest releases and tracks, and the automatic **radio favours them** (adjustable in Settings).

### 🎧 Listen together
- **Open your queue to friends** without stopping the music: show a QR code, they scan it and join.
- **Shared queue**: anyone can add, reorder, remove, skip or pause.
- **Millisecond-level sync**: NTP-style clock offset, a shared playback anchor, and drift corrected by tiny speed changes (a seek only for large gaps).
- **Two connection modes**: same Wi-Fi (WebSocket), or no Wi-Fi at all with Nearby Connections (Bluetooth + Wi-Fi Direct).
- **Blind test** on any playlist: random clips, four choices, faster answers score more (100 to 1000 points), the answer is revealed while the music keeps playing, and a ranking with a podium and streak stats (no bonus points) closes the game. Play alone, or open the session first (QR code) and everyone answers on their own phone; the host runs the game, so it works over both connection modes. Titles are hidden everywhere (mini player, notification, lyrics) until the reveal, and blind test plays are kept out of your history and Wrapped.
- Leaving a session gives you your own queue back.

### 🎨 Design
- The artwork colours the screen through an animated background, a Compose/AGSL port of [Kawarp](https://github.com/better-lyrics/kawarp).
- Neutral glass surfaces, calm motion, Inter and Montserrat typefaces, MingCute icons. Inspired by [Liner](https://github.com/tryliner/desktop).
- Small touches everywhere: the heart pops, play/pause morphs, the tab pill slides, the download ring turns into a check, loading shows skeletons. "Reduce animations" turns them off.
- The animated background is drawn at a quarter of the screen size and 30 fps, and stops in battery saver.

### 🔄 Built-in updates
- On launch, Unison looks for a new [GitHub release](../../releases) and offers to install it (SHA-256 verified).

---

## 🧠 How it works

```
   Phone that owns the queue (alone, or host)            Guests
   ┌────────────────────────────┐              ┌─────────────────────┐
   │ SessionLogic               │    state     │ ClientSession       │
   │  queue · history · anchor  │ ───────────▶ │  mirrors the state  │
   │                            │ ◀─────────── │  sends its requests │
   └─────────────┬──────────────┘   commands   └──────────┬──────────┘
                 ▼                                        ▼
        PlaybackController ──▶ ExoPlayer ◀── stream resolved from YouTube Music
                                  │
                       downloads cache · audio cache
```

- The same queue logic runs alone and together: alone, the phone is its own host.
- **Playback anchor** (`PlayAnchor`): a track, a position and the host time at which that position was true.
- **Sync** (`PlaybackController`, `SyncPolicy`): under 25 ms nothing, up to 150 ms a ±3 % speed nudge, beyond that a seek. Alone, the anchor follows the player instead.
- **Gapless** (`Gapless`): ExoPlayer holds the current and the next track; the session switches to the prepared item instead of reloading.
- **Streams** are resolved by [InnerTubeX](https://github.com/MetrolistGroup/innertubex) just before playback, fetched in bounded ranges, and read from the permanent downloads cache first (`offline/`).
- **Bass Booster** (`BassBoost`): a Media3 audio processor (low-shelf biquad around 100 Hz, input headroom, limiter), updated live without reloading the track.
- **Sources** (`source/`): `MusicSource`, `YouTubeSource`, the addon client, `TrackMatcher` and `SourceResolver` (chosen source first, YouTube Music as a fallback); a network guard checks every hop of a source stream.
- **Library** (`library/`, `artists/`): Room database (schema versioned in `android/app/schemas/`) for favourites, playlists, history, downloads and followed artists.
- **Import** (`importer/`): a RFC 4180 CSV parser with columns detected by header name, then a scored YouTube Music search per line.

The Android app lives in [`android/`](android), the desktop (Linux and Windows) app in [`pc/`](pc), and the account backend in `supabase/`.

---

## 📲 Installation

Download the latest APK from the [**Releases**](../../releases/latest) page, then open it on your phone (allow installation from your browser if Android asks). After that, updates are handled from inside the app.

On a computer, the same page has the desktop app: the AppImage, `.deb` or `.rpm` for Linux, and `Unison_X.Y.Z_x64-setup.exe` for Windows 10 and 11 (it also needs [yt-dlp](https://github.com/yt-dlp/yt-dlp): `winget install yt-dlp`). See [`pc/README.md`](pc/README.md).

**Requirements**
- Android 13 or newer.

---

## 🛠️ Building from source

```bash
git clone https://github.com/LuckyTheCookie/unison.git
cd unison/android
./gradlew assembleDebug        # debug APK (installs next to the release as fr.lulu.unison.dev)
./gradlew testDebugUnitTest    # unit tests
```

You need JDK 17 or newer and the Android SDK (platform 37).

### Signing a release

The release APK is signed with a local key that is never committed. Create `keystore.properties` at the repository root:

```properties
storeFile=/path/to/unison-release.jks
storePassword=…
keyAlias=…
keyPassword=…
```

then:

```bash
./gradlew assembleRelease
```

Without this file the build simply isn't signed with your key.

### Publishing a release (Android and desktop together)

One release holds everything: the APK, the AppImage, the `.deb`, the `.rpm` and the Windows installer (`…_x64-setup.exe`), under one version number.

1. Bump the version in `android/app/build.gradle.kts` (`versionName`, and `versionCode` + 1) and in `pc/package.json`, `pc/src-tauri/tauri.conf.json` and `pc/src-tauri/Cargo.toml`, through a pull request.
2. Once it is merged, tag `main`: `git tag v2.17.0 && git push origin v2.17.0`.
3. The **Release** workflow checks that the tag and both apps carry the same version, builds the signed APK and the desktop packages, and publishes them in one release marked "Latest". The phone's updater reads that latest release; the desktop's reads the newest release that has its own package (the AppImage on Linux, the installer on Windows).

The workflow signs the APK with the repository secrets `ANDROID_KEYSTORE_BASE64`, `ANDROID_STORE_PASSWORD`, `ANDROID_KEY_ALIAS` and `ANDROID_KEY_PASSWORD`.

---

## 🧰 Tech stack

Kotlin · Jetpack Compose · Media3 ExoPlayer (cache and downloads) · InnerTubeX · Room · Coroutines and Flow · kotlinx.serialization · Ktor/OkHttp · Java-WebSocket · Nearby Connections · CameraX and ML Kit · ZXing · Coil · DataStore

Third-party notices: [`android/THIRD_PARTY_NOTICES.md`](android/THIRD_PARTY_NOTICES.md).

---

## ⚠️ Disclaimer

Unison is not affiliated with, nor endorsed by, YouTube or Google. It uses YouTube Music's private API, which may break without notice and whose use may be contrary to YouTube's terms of service. Downloads are meant for personal offline listening inside the app.

## 📄 License

Distributed under the [GNU GPL v3](LICENSE).
