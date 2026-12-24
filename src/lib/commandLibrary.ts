// The command library of the autoexec editor: console variables a player may
// want in autoexec.cfg, each with what it does and a value to start from.
//
// How the list was made (see docs/DESIGN.md, "the command library"): every
// name was found in the program files of Deadlock build 6942 (22 December
// 2026). Ranges and choices marked `menu` are the ones the game's own
// Settings screen uses for the same variable; the others come from the help
// text the game stores next to the name, or from gameinfo.gi. The wording is
// DCMM's own. DCMM checks the names against the installed game when the
// library is shown (console.rs), because updates add and remove commands.

export type CommandCategory = "performance" | "network" | "hud" | "mouse" | "controls" | "shop" | "sound" | "comms" | "access" | "other";

export const COMMAND_CATEGORIES: { id: CommandCategory; label: string }[] = [
  { id: "performance", label: "Frame rate" },
  { id: "network", label: "Network" },
  { id: "hud", label: "HUD" },
  { id: "mouse", label: "Mouse and camera" },
  { id: "controls", label: "Controls" },
  { id: "shop", label: "Shop" },
  { id: "sound", label: "Sound and voice" },
  { id: "comms", label: "Chat and pings" },
  { id: "access", label: "Accessibility" },
  { id: "other", label: "Other" },
];

export interface CommandChoice {
  value: string;
  label: string;
}

export interface ConsoleCommand {
  name: string;
  category: CommandCategory;
  /** What it does, in a sentence or two. */
  what: string;
  kind: "number" | "toggle" | "choice";
  /** The value "Add" writes; the player can change it before and after. */
  value: string;
  min?: number;
  max?: number;
  step?: number;
  /** Shown after a number: "fps", "ms", "s". */
  unit?: string;
  choices?: CommandChoice[];
  /** The game's own Settings screen has this too. */
  menu?: boolean;
}

const SHOW: CommandChoice[] = [
  { value: "0", label: "Never" },
  { value: "1", label: "Only when it is poor" },
  { value: "2", label: "Always" },
];

type Entry = Omit<ConsoleCommand, "category">;

const number = (name: string, value: string, min: number, max: number, step: number, what: string, more: Partial<Entry> = {}): Entry => ({ name, kind: "number", value, min, max, step, what, ...more });
const toggle = (name: string, value: "0" | "1", what: string, more: Partial<Entry> = {}): Entry => ({ name, kind: "toggle", value, what, ...more });
const choice = (name: string, value: string, choices: CommandChoice[], what: string, more: Partial<Entry> = {}): Entry => ({ name, kind: "choice", value, choices, what, ...more });
const MENU = { menu: true } as const;

const LIBRARY: Record<CommandCategory, Entry[]> = {
  performance: [
    number("fps_max", "240", 0, 1000, 1, "The highest frame rate in a match. 0 removes the limit.", { unit: "fps", ...MENU }),
    number("fps_max_ui", "120", 0, 1000, 1, "The highest frame rate in the menus. 0 removes the limit.", { unit: "fps", ...MENU }),
    number("engine_no_focus_sleep", "0", 0, 100, 1, "How long the game rests on every frame while its window is in the background. 0 keeps the full frame rate when you switch to another window.", { unit: "ms" }),
    choice(
      "r_low_latency",
      "1",
      [
        { value: "0", label: "Off" },
        { value: "1", label: "On" },
        { value: "2", label: "On, with boost" },
      ],
      "Low latency mode (NVIDIA Reflex, or AMD Anti-Lag 2 on AMD cards), which cuts the delay between your input and the picture. Boost may cost a few frames per second.",
      MENU,
    ),
    toggle("engine_low_latency_sleep_after_client_tick", "1", "With low latency mode on, the game waits after its own simulation step instead of before it, on frames that have one."),
    number("r_fullscreen_gamma", "2.2", 1.6, 2.6, 0.01, "Brightness in full screen mode. A lower number is brighter; 2.2 is the usual value.", MENU),
  ],
  network: [
    number("rate", "1000000", 133120, 1000000, 1, "The most data per second the game takes from the server, in bytes. The game starts at 786432; 1000000 is the highest it accepts."),
    choice("cl_hud_telemetry_ping_show", "2", SHOW, "Shows your ping on the HUD.", MENU),
    choice("cl_hud_telemetry_frametime_show", "2", SHOW, "Shows the frame time and frame rate on the HUD.", MENU),
    choice("cl_hud_telemetry_net_misdelivery_show", "2", SHOW, "Shows how many of your commands and of the server's updates were lost or came late, in percent.", MENU),
    choice("cl_hud_telemetry_net_detailed", "1", SHOW, "Splits that figure into loss, late delivery and peak jitter.", MENU),
    choice("cl_hud_telemetry_net_quality_graph_show", "1", SHOW, "Shows a graph of jitter, loss and reordering of the network packets.", MENU),
    choice(
      "cl_hud_telemetry_serverrecvmargin_graph_show",
      "1",
      [
        { value: "0", label: "Never" },
        { value: "1", label: "Only when commands queue up" },
        { value: "2", label: "Always" },
      ],
      "Shows a graph of how early or late your commands reach the server before it runs them.",
    ),
    number("cl_hud_telemetry_ping_poor", "100", 1, 1000, 1, "A ping above this counts as poor for the display above.", { unit: "ms" }),
    number("cl_hud_telemetry_frametime_poor", "16", 1, 100, 1, "A frame that takes longer than this counts as poor. 16 ms is 60 frames per second.", { unit: "ms", ...MENU }),
    number("cl_hud_telemetry_net_misdelivery_poor", "1", 0, 2, 0.1, "A share of lost or late packets above this counts as poor.", { unit: "%", ...MENU }),
  ],
  hud: [
    toggle("citadel_hint_system_disable", "1", "Turns off the hints that appear during a match."),
    toggle("citadel_show_all_purchase_toasts", "1", "Shows a message for every item you buy or sell, not only for items from your quick-buy list."),
    choice(
      "citadel_damage_text_cumulative_mode",
      "1",
      [
        { value: "0", label: "Off" },
        { value: "1", label: "Running total" },
        { value: "2", label: "Total once the damage stops" },
      ],
      "Adds the damage you deal to one target up into a single number.",
      MENU,
    ),
    toggle("citadel_damage_text_show_effectiveness", "1", "Shows with every damage number how effective the hit was."),
    toggle("citadel_damage_text_show_unit_health", "1", "The large number shows the health the target has left instead of the damage dealt."),
    choice(
      "citadel_hud_objective_health_enabled",
      "1",
      [
        { value: "0", label: "Off" },
        { value: "1", label: "Shrines, Patron, Mid Boss" },
        { value: "2", label: "Tier 1 and tier 2" },
        { value: "3", label: "Barracks" },
      ],
      "Health bars of objectives on the HUD, and for which of them.",
    ),
    toggle("citadel_unit_status_show_health_value", "1", "Shows health as a number in health bars.", MENU),
    toggle("citadel_unit_status_show_ally_health_value", "1", "Shows a number on your teammates' health bars when they take damage.", MENU),
    toggle("citadel_unit_status_show_critical_state", "1", "Shows text and movement on the health bars of enemies who are nearly dead.", MENU),
    choice(
      "citadel_unit_status_hero_name_mode",
      "1",
      [
        { value: "0", label: "Player name" },
        { value: "1", label: "Hero name" },
        { value: "2", label: "Nothing" },
      ],
      "What stands above other heroes' health bars.",
      MENU,
    ),
    toggle("citadel_new_ping_minimap_left_click", "1", "A left click on the minimap opens the ping wheel, like the ping key. An ability that targets the minimap keeps the click."),
    toggle("citadel_streaming_mode_enabled", "1", "Streamer mode: hides player names in matches and in the menus.", MENU),
    toggle("speedometer_ui_enable", "1", "Shows a speedometer for your hero.", MENU),
    toggle("citadel_21x9_clamp_hud", "1", "On a 21:9 screen, keeps the HUD in the middle instead of at the edges.", MENU),
  ],
  mouse: [
    number("sensitivity", "1", 0.05, 8, 0.01, "Mouse sensitivity.", MENU),
    number("sensitivity_y_scale", "1", 0, 2, 0.01, "Multiplies the mouse's up and down movement. At 1 it is as fast as left and right.", MENU),
    number("zoom_sensitivity_ratio", "1", 0.03, 3, 0.01, "Mouse sensitivity while zoomed in, compared with not zoomed.", MENU),
    number("m_yaw", "0.022", 0.001, 0.1, 0.001, "How far the view turns for one step of the mouse, before sensitivity. 0.022 is the usual value of Source games; change it only to match another game."),
    number("citadel_camera_hero_fov", "90", 75, 90, 1, "Field of view of the camera behind your hero, in degrees.", MENU),
    toggle("citadel_camera_pitch_inverted", "1", "Inverts the mouse: forward looks down, back looks up.", MENU),
    toggle("cl_citadel_zoom_is_toggle", "1", "Zoom stays on until the zoom key is pressed again, instead of only while it is held.", MENU),
    toggle("citadel_reduce_camera_shake", "1", "Reduces the camera shake from hits, explosions and other effects.", MENU),
    number("citadel_mouse_cursor_scale", "1", 0.4, 3, 0.1, "Size of the mouse cursor, as a multiple of the normal size.", MENU),
  ],
  controls: [
    toggle("cl_citadel_cancel_with_ability_key_enabled", "1", "An ability can be cancelled with its own key as well as with the cancel key.", MENU),
    number("cl_citadel_ability_alt_cast_hold_time", "0.2", 0.02, 0.3, 0.01, "How long an ability key must be held for the alternate cast.", { unit: "s", ...MENU }),
    number("cl_citadel_ability_alt_cast_instant_cast_double_tap_timeout", "0.2", 0.02, 0.3, 0.01, "How soon a second tap must follow to count as a double tap for the alternate cast.", { unit: "s", ...MENU }),
  ],
  shop: [
    toggle("citadel_auto_queue_build", "1", "Puts the items of your build on the quick-buy list when a match starts.", MENU),
    toggle("citadel_quickbuy_auto_buy_default", "1", "Near a shop, buys the quick-buy items you can afford by itself.", MENU),
    toggle("citadel_shop_open_focus_search", "1", "Opening the shop puts the keyboard into its search box.", MENU),
    toggle("citadel_shop_search_use_name_only", "1", "The shop's search looks at item names only, not at their descriptions.", MENU),
    toggle("citadel_shop_scroll_snap_to_tiers", "1", "The mouse wheel moves the shop's list of all items one price tier at a time.", MENU),
    toggle("citadel_shop_hide_empty_tiers", "1", "Hides price tiers with no match while you search or filter the shop."),
  ],
  sound: [
    number("volume", "0.5", 0, 1, 0.01, "Master volume, from 0 to 1.", MENU),
    number("snd_gamevolume", "1", 0, 1, 0.01, "Volume of the sounds of the match, from 0 to 1.", MENU),
    number("snd_musicvolume", "0", 0, 1, 0.01, "Volume of the menu music, from 0 to 1. 0 turns it off.", MENU),
    number("snd_voipvolume", "1", 0, 2, 0.02, "Volume of other players' voice chat, from 0 to 2.", MENU),
    toggle("snd_mute_losefocus", "0", "Mutes the game while its window is in the background. Off keeps the sound playing.", MENU),
    number("voice_threshold", "-60", -120, 0, 1, "Your voice is sent only while the microphone is louder than this, in decibels. -120 lets everything through.", { unit: "dB", ...MENU }),
    choice(
      "speaker_config",
      "0",
      [
        { value: "0", label: "Headphones" },
        { value: "2", label: "Two speakers" },
      ],
      "What the sound is mixed for.",
      MENU,
    ),
  ],
  comms: [
    toggle("citadel_allow_party_text", "0", "Text chat from the players in your party is shown.", MENU),
    toggle("citadel_allow_party_voice", "0", "Voice chat from the players in your party is heard.", MENU),
    toggle("citadel_allow_party_pings", "0", "Pings from the players in your party are shown.", MENU),
    toggle("citadel_allow_ally_text", "0", "Text chat from teammates outside your party is shown.", MENU),
    toggle("citadel_allow_ally_voice", "0", "Voice chat from teammates outside your party is heard.", MENU),
    toggle("citadel_allow_ally_pings", "0", "Pings from teammates outside your party are shown.", MENU),
    toggle("citadel_allow_opponent_text", "0", "Text chat from the other team is shown.", MENU),
    toggle("citadel_allow_spectated_text", "0", "Text chat of the players you are watching as a spectator is shown.", MENU),
    toggle("citadel_allow_spectated_pings", "0", "Pings of the players you are watching as a spectator are shown.", MENU),
    toggle("player_ping_indicator_enabled", "1", "Markers at the edge of the screen point to your teammates' pings.", MENU),
    toggle("citadel_use_contextual_ping_wheel_option", "1", "Slot 5 of the ping wheel changes with the situation in the match.", MENU),
  ],
  access: [
    toggle("cl_citadel_auto_fire", "1", "Your weapon fires without holding the fire key. Pressing fire stops it, pressing again resumes.", MENU),
    toggle("cl_citadel_auto_move", "1", "A double tap on the forward key keeps you moving forward until forward or back is pressed.", MENU),
    toggle("cl_citadel_auto_mantle_forward", "1", "Climbs onto a ledge you walk into forwards, without the jump key.", MENU),
    toggle("cl_citadel_auto_mantle_backward", "1", "Climbs onto a ledge you back into, without the jump key.", MENU),
    toggle("cl_citadel_auto_mantle_in_air", "1", "Climbs onto a ledge you move into while in the air, without the jump key.", MENU),
    toggle("r_light_sensitivity_mode", "1", "Reduces flashing and strobing effects. It does not remove all of them.", MENU),
    toggle("citadel_custom_ui_colors", "1", "Uses colorblind-friendly colors and the colors you chose for enemies in the game's settings.", MENU),
    toggle("closecaption", "1", "Shows subtitles for what is said in the match.", MENU),
    number("citadel_subtitles_font_size", "20", 12, 32, 1, "Size of the subtitles.", { unit: "px", ...MENU }),
  ],
  other: [
    toggle("mm_prefer_solo_only", "1", "When you queue alone, asks matchmaking to prefer other players who queue alone."),
    toggle("citadel_activate_window_on_unpause", "1", "Brings the game window to the front when a paused match is about to go on.", MENU),
    toggle("citadel_english_hero_names", "1", "Shows hero names in English whatever language the game is set to.", MENU),
    toggle("citadel_english_mod_names", "1", "Shows item names in English whatever language the game is set to.", MENU),
    toggle("citadel_hero_specific_settings_enabled", "1", "Lets each hero have settings and key binds of its own.", MENU),
  ],
};

/** Every command of the library, category by category. */
export const COMMANDS: ConsoleCommand[] = COMMAND_CATEGORIES.flatMap(({ id }) => LIBRARY[id].map((entry) => ({ ...entry, category: id })));

/** The value of a toggle as the file may write it. */
export function isOn(value: string): boolean {
  const v = value.trim().toLowerCase();
  return v === "1" || v === "true";
}

/**
 * A value from the file as the command's control can show it: a known
 * choice, 0 or 1 for a toggle, a number inside the range. `null` when the
 * file holds something else (the control then shows the file's text).
 */
export function fits(command: ConsoleCommand, value: string): string | null {
  const v = value.trim();
  if (command.kind === "toggle") return /^(0|1|true|false)$/i.test(v) ? (isOn(v) ? "1" : "0") : null;
  if (command.kind === "choice") {
    const found = command.choices?.find((c) => c.value === v || (v !== "" && Number(c.value) === Number(v)));
    return found ? found.value : null;
  }
  if (v === "" || !Number.isFinite(Number(v))) return null;
  return v;
}
