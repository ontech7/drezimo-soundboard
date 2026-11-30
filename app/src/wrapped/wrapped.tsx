import { invoke } from "@tauri-apps/api/core";
import type { ReactNode } from "react";
import type { Rgb } from "../customPages";
import {
  BoltIcon,
  CalendarIcon,
  GamepadIcon,
  MicrophoneIcon,
  MoonIcon,
  ShortcutIcon,
  SoundIcon,
  VoiceChangerIcon,
} from "../icons";

/** A month as the Wrapped tells it (src-tauri/src/stats.rs) */
export interface Wrapped {
  month: string;
  sounds: number;
  /** The month before's sounds, when it had a Wrapped of its own */
  previous: number | null;
  activeDays: number;
  bestStreak: number;
  topSounds: Ranked[];
  topVoices: Ranked[];
  topMacros: Ranked[];
  voices: number;
  macros: number;
  tasks: number;
  knobSteps: number;
  recorded: number;
  replays: number;
  games: number;
  /** Presses of each of the 36 pads */
  pads: number[];
  /** Sounds on each day of the month */
  days: number[];
  hours: number[];
  /** Read from Voicemod's log, from before the app counted: sounds, days and hours only */
  imported: boolean;
  newTrophies: TrophyId[];
  /** All those won up to the end of that month */
  trophies: number;
}

export interface Ranked {
  id: string;
  name: string;
  count: number;
}

export interface Trophy {
  id: TrophyId;
  /** The day it was won, as YYYY-MM-DD */
  won: string | null;
}

type Group = "sounds" | "days" | "moments" | "hands" | "voices" | "creator" | "computer" | "games";

/** Every trophy by its group, in the order Settings shows them (src-tauri/src/stats.rs) */
export const TROPHY_GROUPS = {
  sounds: [
    "firstSound",
    "sounds1k",
    "sounds10k",
    "sounds50k",
    "sounds100k",
    "day100",
    "day500",
    "month1k",
    "month5k",
    "collector100",
    "collector500",
    "collector1k",
  ],
  days: [
    "streak7",
    "streak30",
    "streak100",
    "streak365",
    "days30",
    "days100",
    "days365",
    "days1000",
    "year1",
    "year2",
    "year5",
    "wrapped6",
    "wrapped12",
    "wrapped24",
    "comeback",
  ],
  moments: ["nightOwl", "earlyBird", "midnight", "newYear", "christmas", "halloween", "ferragosto", "friday17"],
  hands: ["rapidFire", "allPads", "onePad500", "knob10k", "knob1m"],
  voices: ["voices10Day", "voices50", "voiceLoads1k", "macros50", "macros1k"],
  creator: ["recorded1", "recorded25", "recorded100", "replay1", "replay50"],
  computer: ["tasks100", "roulette100", "random100"],
  games: ["firstGame", "allGames", "games100", "moles40", "simon12", "simon20", "memory18", "reflex220", "snake25", "snake60"],
} as const;

export type TrophyId = (typeof TROPHY_GROUPS)[Group][number];

export const GROUP_LOOKS: Record<Group, { icon: ReactNode; colour: Rgb }> = {
  sounds: { icon: <SoundIcon />, colour: [49, 209, 88] },
  days: { icon: <CalendarIcon />, colour: [255, 176, 32] },
  moments: { icon: <MoonIcon />, colour: [155, 92, 255] },
  hands: { icon: <BoltIcon />, colour: [255, 210, 31] },
  voices: { icon: <VoiceChangerIcon />, colour: [36, 200, 224] },
  creator: { icon: <MicrophoneIcon />, colour: [255, 95, 162] },
  computer: { icon: <ShortcutIcon />, colour: [24, 200, 180] },
  games: { icon: <GamepadIcon />, colour: [200, 60, 255] },
};

export function groupOf(trophy: TrophyId): Group {
  const groups = Object.keys(TROPHY_GROUPS) as Group[];
  return groups.find((group) => (TROPHY_GROUPS[group] as readonly string[]).includes(trophy)) ?? "sounds";
}

/** A pad's presses as a colour from cold to hot; none for a pad never pressed */
const STOPS: Rgb[] = [
  [27, 58, 138],
  [36, 200, 224],
  [49, 209, 88],
  [255, 210, 31],
  [255, 77, 58],
];

export function heat(value: number, max: number): Rgb | null {
  if (value <= 0 || max <= 0) return null;
  const at = Math.sqrt(value / max) * (STOPS.length - 1);
  const index = Math.min(Math.floor(at), STOPS.length - 2);
  const part = at - index;
  return STOPS[index].map((level, channel) => Math.round(level + (STOPS[index + 1][channel] - level) * part)) as Rgb;
}

/** The month's name in the window's language, with or without its year */
export function monthName(month: string, locale: string, withYear = true): string {
  const [year, number] = month.split("-").map(Number);
  const date = new Date(year, number - 1, 1);
  const name = new Intl.DateTimeFormat(locale, withYear ? { month: "long", year: "numeric" } : { month: "long" }).format(date);
  return withYear ? name.charAt(0).toUpperCase() + name.slice(1) : name;
}

export const loadWrapped = (month: string) => invoke<Wrapped | null>("wrapped", { month });
export const loadMonths = () => invoke<string[]>("wrapped_months");
export const loadTrophies = () => invoke<Trophy[]>("trophies");

/** What the board shows meanwhile (src-tauri/src/controller/show.rs) */
export interface BoardShow {
  leds: (Rgb | null)[];
  blink: number[];
  heading: string;
  name: string;
  detail: string;
}

export function showOnBoard(show: BoardShow | null): void {
  invoke("show_on_board", { show }).catch((error) => console.error("cannot show the Wrapped on Drezimo", error));
}
