# MoS Hub

Eine Windows-App für Maus, Headset und Tastatur. Sie ersetzt Logitech G HUB und ATK HUB.
Gebaut mit Rust und Tauri 2. Die Oberfläche ist Vanilla HTML/CSS/JS ohne Build-Schritt.

| Gerät | Treiber | Lesen | Schreiben |
|---|---|---|---|
| ASTRO A50 Gen 5 | `crates/drv-a50` | Akku, Laden, ChatMix, Lautstärke | EQ, Sidetone, Noise Gate, LED, Lautstärke · **an**, Protokoll an der Hardware bestätigt |
| VXE R1 Pro Max | `crates/drv-atk` | Akku, Polling, DPI-Stufen + Farben, Sensor, Tasten (roh) | **aus**, bis die Lesewerte an der Hardware stimmen |
| CIDOO QK61 V2 | `crates/drv-via` | Licht, Belegung aller Ebenen, Makros | **aus**, bis die Tastatur überhaupt erkannt wird |

Schreiben pro Gerät schaltest du unter *Einstellungen → Geräte* frei.

## Aufbau

```
crates/
  core/      Gerätemodell (Device-Trait, Fähigkeiten, Events), Einstellungen, Profile
  hid/       HID-Thread: Hotplug, verbunden / ruhend / getrennt, Schreib-Bündelung
  drv-a50/   ASTRO A50 Gen 5        (proto.rs = reines Protokoll mit Tests)
  drv-atk/   VXE R1 Pro Max (ATK)   (proto.rs)
  drv-via/   VIA-Tastaturen         (proto.rs)
  drv-mock/  Demo-Geräte
app/         Tauri: Befehle, Tray, Overlay, Autostart, Profil-Automatik
ui/          Oberfläche (läuft auch im Browser mit Demo-Daten)
.github/workflows/   build.yml (Installer, Releases), pages.yml (Download-Seite)
site/        Download-Seite für GitHub Pages
installer/   build-install.ps1 (lokal bauen + installieren), Kopien der Workflows
```

Grundideen:

- **Ein Treiber-Trait für alles.** Jeder Treiber liefert Infos, Fähigkeiten, Werte und nimmt Änderungen an. Die Oberfläche baut ihre Bedienelemente aus den Fähigkeiten.
- **Rust hält den Zustand.** Die Oberfläche bekommt Events (`device`, `profile`) statt ständig zu fragen.
- **Ein HID-Thread.** Schnelle Änderungen am selben Wert werden 140 ms gesammelt: ein gezogener Slider ist ein Schreibvorgang.
- **Ruhend statt getrennt.** Zwei Zeitüberschreitungen in Folge heißen „ruht“. Getrennt wird nur, wenn das Gerät aus der USB-Liste verschwindet oder ein echter HID-Fehler kommt.
- **Daten** liegen in `%APPDATA%\MoS Hub\`: `settings.json`, `profiles.json`, `history.json`, `logs\moshub.log`.

## Bauen

### Über GitHub (Releases, Auto-Update, Download-Seite)

Repository: <https://github.com/Molulrr/mos-hub> · Download-Seite: <https://molulrr.github.io/mos-hub/>

- `.github/workflows/build.yml` baut bei jedem Push den Installer. Bei einem Tag `v*` entsteht ein Release mit
  `MoS Hub_<version>_x64-setup.exe`, der Signatur `.sig` und `latest.json`.
- Die App liest `releases/latest/download/latest.json`, prüft die Signatur mit dem öffentlichen Schlüssel aus
  `app/tauri.conf.json` und installiert auf Klick (Installer im Modus „passive“, danach Neustart).
- `.github/workflows/pages.yml` veröffentlicht `site/` auf GitHub Pages. Version, Größe und Änderungen lädt die
  Seite live aus der GitHub-API.

**Signierschlüssel:** `installer\build-install.ps1` erzeugt ihn beim ersten Lauf unter
`%USERPROFILE%\.tauri\moshub.key` und trägt den öffentlichen Teil in `app/tauri.conf.json` ein.
Der private Teil gehört als Secret `TAURI_SIGNING_PRIVATE_KEY` ins Repository
(`installer\GitHub-Secret vorbereiten.cmd` legt ihn in die Zwischenablage und öffnet die Seite).
Den Schlüssel sichern: Geht er verloren, können installierte Versionen keine Updates mehr annehmen.

**Neue Version veröffentlichen:** Version in `Cargo.toml`, `app/tauri.conf.json` und `package.json` erhöhen,
`RELEASE_NOTES.md` neu schreiben, committen, Tag `vX.Y.Z` pushen.

### Auf dem PC

Voraussetzungen: Rust (stable), Node.js, WebView2 (ist in Windows 11 dabei).

```powershell
npm install
npm run dev     # startet die App im Entwicklermodus
npm run build   # Installer in target\release\bundle\nsis\
cargo test --workspace --exclude mos-hub   # Protokoll-Tests
```

Die Oberfläche allein: `ui\index.html` über einen lokalen Server öffnen (z. B. `npx serve ui`). Ohne Tauri läuft sie mit Demo-Geräten.

## Bekannte Grenzen

- Kompiliert wurde dieser Stand noch nicht. Die Protokoll-Tests liefen, der Rest wird beim ersten GitHub-Build geprüft.
- Maus-Tastenbelegung und Maus-Makros: nur Rohdaten lesen. Das Schreib-Format kommt nach einem Mitschnitt mit USBPcap und Wireshark.
- Overlay erscheint über randlosen Vollbild-Spielen, nicht über exklusivem Vollbild.
- Die Anzeigeschrift Unbounded wird aus dem Netz geladen. Ohne Internet nimmt die App Segoe UI.
- Der Installer ist nicht mit einem gekauften Zertifikat signiert. Windows SmartScreen warnt deshalb beim ersten Start.
- Optional aus dem Plan, noch nicht drin: A50 per Klick als Standard-Audiogerät.
