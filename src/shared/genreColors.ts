import type { CSSProperties } from "react";
import type { GenreColor } from "../ipc/bindings/GenreColor";
import { legibleOn } from "./legibleColor";

/**
 * The backgrounds a library row's text sits on, in each theme: the pane's
 * and the alternate rows' (App.css's `--pane-bg` and `--row-alt`; a test
 * keeps them alike).
 */
export const THEME_BACKGROUNDS = {
  light: ["#ffffff", "#f8f8f9"],
  dark: ["#232326", "#29292d"],
} as const;

/** A genre as compared: case and surrounding spaces aside (Rust's `genre_key`). */
const genreKey = (genre: string) => genre.trim().toLowerCase();

/**
 * A genre's color as each theme shows it, legible on its backgrounds, as
 * CSS variables: the `genre-colored` class (App.css) picks the theme's.
 */
export function genreLook(color: string): CSSProperties {
  return {
    "--genre-light": legibleOn(color, THEME_BACKGROUNDS.light),
    "--genre-dark": legibleOn(color, THEME_BACKGROUNDS.dark),
  } as CSSProperties;
}

/**
 * The library's tracks colored by their genre (milestone 21, item 4; the
 * owner's, 2026-12-28): Settings' "Genre colors", each genre's look worked
 * out once; `lookOf` gives a track's genre's, undefined for any other (the
 * text's color).
 */
export function genreLooks(colors: readonly GenreColor[]) {
  const looks = new Map(colors.map(({ genre, color }) => [genreKey(genre), genreLook(color)]));
  return (genre: string | null): CSSProperties | undefined =>
    genre === null ? undefined : looks.get(genreKey(genre));
}
