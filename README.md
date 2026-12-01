# DJ Milongón

DJ Milongón is a desktop app for DJing Argentine tango **milongas**:

- Organize your music into **tandas**, with **cortinas** between them.
- Play the milonga on your speakers while previewing tracks on headphones.
- Show the current tanda (orchestra, singer, years, genre and style) on a second screen for the dancers.

It runs on macOS first, with Windows support planned. Built with [Tauri 2](https://tauri.app) (a Rust core) and React + TypeScript.

> Status: early development, built milestone by milestone (see `CLAUDE.md`). Working so far: drag tracks from Finder into tandas, edit the milonga and its metadata, save and open milongas, play them (with headphone preview and cortina fade).

## Concepts

| Term        | Meaning in the app                                                                                                                                                                                                                       |
| ----------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Milonga** | A saved event playlist (one `.milonga` YAML file): tandas, with a cortina slot between each pair                                                                                                                                         |
| **Tanda**   | A set of about 3–4 tracks. Its orchestra, singer, years and genre (Tango/Vals/Milonga) come from the track tags by default and can be overridden; its style (Traditional/Nuevo/Alternative) is chosen per tanda, Traditional by default. |
| **Cortina** | A short interlude between tandas. It plays in full, or the DJ fades it early, followed by 1 second of silence.                                                                                                                           |
| **Display** | A second window for a projector or TV showing the current tanda and its tracks                                                                                                                                                           |

## Prerequisites (macOS)

- Xcode Command Line Tools: `xcode-select --install`
- Rust (stable): <https://rustup.rs>
- Node.js LTS: `brew install node`

## Development

```sh
npm install
npm run tauri dev      # run the app with hot reload
```

## Tests and checks

```sh
npm test               # frontend tests (Vitest)
npm run test:rust      # Rust tests
npm run lint           # ESLint
npm run lint:rust      # Clippy
npm run format         # Prettier
```

## Build

```sh
npm run tauri build    # produces a .app and .dmg under src-tauri/target/release/bundle/
```
