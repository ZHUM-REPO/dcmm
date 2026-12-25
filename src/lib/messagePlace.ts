// Where the messages of DCMM appear in its window.

import { readPref, writePref } from "./prefs";

export const PLACES = [
  { id: "top-left", label: "Top left" },
  { id: "top", label: "Top middle" },
  { id: "top-right", label: "Top right" },
  { id: "bottom-left", label: "Bottom left" },
  { id: "bottom", label: "Bottom middle" },
  { id: "bottom-right", label: "Bottom right" },
] as const;

export type Place = (typeof PLACES)[number]["id"];

const USUAL: Place = "bottom-left";

export function readPlace(): Place {
  const value = readPref("messages");
  return PLACES.find((p) => p.id === value)?.id ?? USUAL;
}

/** Tells the styles where they go. */
export function applyPlace(place: Place): void {
  document.documentElement.dataset.messages = place;
}

export function savePlace(place: Place): void {
  writePref("messages", place);
  applyPlace(place);
}
