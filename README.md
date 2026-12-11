<div style="display: flex; gap: 1rem;">
  <img src="fastlane/metadata/android/en-US/images/icon.png" alt="Kakalist app icon" width="200" height="200" />
  <div>
      <h1>Kakalist</h1>
      <h3>A Material Design YouTube Music client for Android, iOS and desktop</h3>
      <div style="display: flex; gap: 1rem;">
        <a href="https://github.com/PastaHimself/Kakalist/releases"><img src="https://img.shields.io/github/v/release/PastaHimself/Kakalist?style=for-the-badge&labelColor=0d1117" alt="Latest release" /></a>
        <a href="https://github.com/PastaHimself/Kakalist/blob/main/LICENSE"><img src="https://img.shields.io/github/license/PastaHimself/Kakalist?style=for-the-badge&labelColor=0d1117" alt="License" /></a>
        <a href="https://github.com/PastaHimself/Kakalist/releases"><img src="https://img.shields.io/github/downloads/PastaHimself/Kakalist/total?style=for-the-badge&labelColor=0d1117" alt="Downloads" /></a>
      </div>
  </div>
</div>

<br>

> [!WARNING]
> <details>
>   <summary>The use of Kakalist to access YouTube Music may violate YouTube's Terms of Service.</summary>
>   <p>You use Kakalist at your own risk. You are solely responsible for any consequences. Kakalist's contributors are not liable for damages, claims or actions against your account. There have been no reports of bans or restrictions for clients of this kind, but that does not guarantee your account's safety.</p>
> </details>
>
> YouTube Music is region-restricted. If the service is unavailable in your region, you need a [VPN or proxy in a supported region](https://one.one.one.one/) to use the app. [Changing your DNS](https://developers.cloudflare.com/1.1.1.1/setup/) can bypass some blocks.

<!---

DO NOT REMOVE THIS SECTION, I WANT TO ADD IT LATER!!!
---
<div align="center">

<h1><a id="screenshots"></a>Screenshots</h1>

<img src="fastlane/metadata/android/en-US/images/screenshots/screenshot_1.png" alt="Home screen" width="30%" />
<img src="fastlane/metadata/android/en-US/images/screenshots/screenshot_2.png" alt="Artist screen" width="30%" />
<img src="fastlane/metadata/android/en-US/images/screenshots/screenshot_3.png" alt="Recognize music screen" width="30%" />
<img src="fastlane/metadata/android/en-US/images/screenshots/screenshot_4.png" alt="Listen together screen" width="30%" />
<img src="fastlane/metadata/android/en-US/images/screenshots/screenshot_5.png" alt="Player screen" width="30%" />
<img src="fastlane/metadata/android/en-US/images/screenshots/screenshot_6.png" alt="Player lyrics screen" width="30%" />

</div>
-->

## Features

- YouTube Music playback with or without signing in
- Android 7+, iOS 15+, Windows 10+, macOS 15+ and Linux support
- Material 3 Expressive design
- Discord Rich Presence and scrobbling through Last.fm and ListenBrainz
- No ads
- Listen Together for shared playback online
- Casting to Google Cast, F-Cast and SONOS devices, and over DLNA (Android and desktop)
- Backup and playlist imports from 30+ clients and 6 services
- Music recognition through Shazam
- Lyrics with translation and romanization
- Translations in over 15 languages
- Video playback (Android and desktop)
- Content filters for AI-generated content, explicit-only playback and SFW-only playback
- Canvas from Apple Music, Spotify and YouTube Music
- Player, thumbnail, miniplayer and background styles
- Custom fonts and app icons

## Performance: one Home paging decision

![Kotlin/JVM time per 4,000 Home paging checks: Metrolist versus Kakalist was 3.996 vs 0.134 ms away from the end, 5.055 vs 0.256 ms at the edge with chips, and 0.082 vs 0.182 ms with a known cursor. Lower is better.](benchmarks/home-pagination/results/home-pagination.svg)

On the same 24-category fixture, Kakalist skipped 96,000 chip reads when the list was far from the end. Both versions made the same decisions about fetching another page. **Metrolist was faster when the next-page cursor was already known.** This compares the two revisions’ Kotlin code on a Linux JVM, not Android scrolling, startup, playback or overall app speed. [Method, versions and raw samples](benchmarks/home-pagination/README.md).

## Install

Releases are built from this repository and attached to the [releases page](https://github.com/PastaHimself/Kakalist/releases). Each release carries the Android APK, the iOS IPA and the desktop packages.

Setup guides: [Android](docs/install/android.md) · [iOS](docs/install/ios.md) · [Windows](docs/install/windows.md) · [macOS](docs/install/macos.md) · [Linux](docs/install/linux.md)

Android builds keep the package id `com.metrolist.music`, so they install over an existing Metrolist install of the same signing key.

## Build from source

You need a JDK 21 and the Android SDK. `make deps` installs both through SDKMAN and `sdkmanager`. See [development.md](docs/development.md) for the full setup and the code map.

```sh
./gradlew :androidApp:assembleDebug
./gradlew :desktopApp:build
make ios-build
```

`make help` lists the packaging targets, including the AppImage, Flatpak and AUR builds in `Makefile`.

## Translations

String catalogs live in `shared/src/commonMain/composeResources/values*/strings.xml`; Android and desktop both read from them. English belongs in `values/`, and the existing locale catalogs were contributed to the upstream project through [Weblate](https://hosted.weblate.org/engage/metrolist/). See [strings.md](docs/strings.md) before you touch a catalog.

## Contributing

To contribute code, start with the [developer docs](docs/README.md) and [AGENTS.md](AGENTS.md). Each pull request should cover one task, and `make lint` and `make test` should pass before you open it.

Kakalist is a fork of [Metrolist](https://github.com/MetrolistGroup/Metrolist) and follows the same layout: `androidApp`, `desktopApp`, `iosApp` and `shared`, plus the protobuf and decoder modules. Changes that belong to the upstream project are better sent upstream.

## Special thanks

Kakalist uses these projects and services.

<table>
  <thead>
    <tr>
      <th align="center">Project</th>
      <th align="center">Contribution</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td align="center"><a href="https://github.com/aleksey-saenko/MusicRecognizer">MusicRecognizer</a></td>
      <td>Music recognition through the Shazam API</td>
    </tr>
    <tr>
      <td align="center"><a href="https://github.com/MetrolistGroup/innertubex">InnerTubeX</a></td>
      <td>YouTube streaming engine, developed with help from <a href="https://github.com/ZemerTeam/">ZemerTeam</a></td>
    </tr>
    <tr>
      <td align="center">Lyprio</td>
      <td>Lyrics provider</td>
    </tr>
    <tr>
      <td align="center"><a href="https://github.com/MetrolistGroup/metroserver">metroserver</a></td>
      <td>Listen Together real-time synchronization backend</td>
    </tr>
  </tbody>
</table>

<br>

## Contributors

<a href="https://github.com/PastaHimself/Kakalist/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=PastaHimself/Kakalist" alt="Contributors" />
</a>

Kakalist is maintained by [PastaHimself](https://github.com/PastaHimself). It is a fork of Metrolist, built by [the Metrolist development team](https://github.com/MetrolistGroup) and released under the [GPL-3.0](LICENSE).

See the [upstream contributors](https://github.com/MetrolistGroup/Metrolist/graphs/contributors) and the [developer docs](docs/README.md). Kakalist also has a standalone experimental [Rust offline player](rust/player/README.md).

<br>

> [!WARNING]
> <h2>Legal disclaimer</h2>
> <p>This project is not affiliated with, funded, authorized or endorsed by YouTube, Google LLC, MetroList MLS, or their affiliates and subsidiaries.</p>
>
> <p>All trademarks, service marks, and intellectual property rights referenced in this project belong to their respective owners.</p>

<br/>

<div align="center">

**This project stands with Palestine 🇵🇸**

</div>
