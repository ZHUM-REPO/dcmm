// The lists on DCMM's own server.

/** How a file of a mod works for somebody. */
export type HowItWorks = "crash" | "looks" | "sound" | "nothing" | "works";

/** How many people said what about one file. */
export type Votes = Record<HowItWorks, number>;

/** The file of a mod that something is said about. */
export interface AboutFile {
  /** Its number on GameBanana. */
  file: number;
  model: string;
  itemId: number;
  modName: string;
  fileName: string;
}

/** What was said on this PC. */
export interface Said {
  kind: HowItWorks;
  model: string;
  itemId: number;
  modName: string;
  fileName: string;
  build: number;
  at: number;
}

export interface CommonsState {
  /** Where the server is; null: there is none. */
  server: string | null;
  /** By the number of the file. */
  said: Record<number, Said>;
}

/** Which of the lists are used. */
export interface CommonsSettings {
  /** Somebody decided, one way or the other. */
  asked: boolean;
  /** What people say about the files of mods is shown, and can be added to. */
  reports: boolean;
}
