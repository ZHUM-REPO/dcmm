import type { GbSort } from "./types";

/** The orders of the Mods Store, as its list and the settings name them. */
export const SORTS: { value: GbSort; label: string }[] = [
  { value: "default", label: "Recently active" },
  { value: "newest", label: "Newest" },
  { value: "updated", label: "Last Updated" },
  { value: "likes", label: "Most liked" },
  { value: "views", label: "Most viewed" },
  { value: "downloads", label: "Most downloaded" },
  { value: "comments", label: "Most commented" },
  { value: "latestComment", label: "Latest comment" },
  { value: "oldest", label: "Oldest" },
  { value: "name", label: "Name, A to Z" },
  { value: "nameReverse", label: "Name, Z to A" },
];
