import { invoke } from "@tauri-apps/api/core";
import type {
  ArtistPage, Cmd, CollectionPage, HistoryEntry, Lyrics, Palette, PlayContext, PlaylistSummary, PlaylistTrack,
  Saved, Section, SearchFilter, Settings, Snapshot, Subscription, Track, YtItem,
} from "./types";

export const search = (query: string, filter: SearchFilter) => invoke<YtItem[]>("search", { query, filter });
export const suggestions = (input: string) => invoke<string[]>("suggestions", { input });
export const home = () => invoke<Section[]>("home");
export const collection = (browseId: string) => invoke<CollectionPage>("collection", { browseId });
export const artist = (browseId: string) => invoke<ArtistPage>("artist", { browseId });
export const browse = (browseId: string, params: string | null = null) => invoke<Section[]>("browse", { browseId, params });
export const related = (videoId: string) => invoke<Section[]>("related", { videoId });
export const radio = (videoId: string) => invoke<Track[]>("radio", { videoId });
export const lyrics = (track: Track) => invoke<Lyrics | null>("lyrics", { track });
export const palette = (url: string) => invoke<Palette>("palette", { url });

export const snapshot = () => invoke<Snapshot>("snapshot");
export const dispatch = (cmd: Cmd) => invoke<void>("dispatch", { cmd });
export const playTracks = (tracks: Track[], index = 0, shuffle = false, ctx: PlayContext | null = null) =>
  invoke<void>("play_tracks", { tracks, index, shuffle, ctx });
export const setVolume = (volume: number) => invoke<void>("set_volume", { volume });
export const setBass = (level: number) => invoke<void>("set_bass", { level });
export const sleepTimer = () => invoke<import("./types").SleepStatus | null>("sleep_timer");
export const setSleepTimer = (minutes: number | null) => invoke<boolean>("set_sleep_timer", { minutes });
export const cancelSleepTimer = () => invoke<void>("cancel_sleep_timer");
export const getSettings = () => invoke<Settings>("get_settings");
export const accountEmail = () => invoke<string | null>("account_email");
export const accountSignIn = (email: string, password: string) => invoke<boolean>("account_sign_in", { email, password });
export const accountSignUp = (email: string, password: string) => invoke<boolean>("account_sign_up", { email, password });
export const accountSignOut = () => invoke<void>("account_sign_out");
export interface SyncReport { plays: number; favorites: number; playlists: number; otherAccount: boolean }
export const syncNow = () => invoke<SyncReport>("sync_now");
export const syncOtherAccount = () => invoke<boolean>("sync_other_account");
export const syncAdopt = (keepHere: boolean) => invoke<SyncReport>("sync_adopt", { keepHere });
export interface RemoteDevice { id: string; name: string; track: Track | null; positionMs: number; playing: boolean; pickable: boolean }
export interface RemoteStatus { target: string | null; devices: RemoteDevice[] }
export const remoteStatus = () => invoke<RemoteStatus>("remote_status");
export const remoteChoose = (device: string | null) => invoke<void>("remote_choose", { device });
export interface ResumeOffer { device: string; track: Track; positionMs: number; deviceName: string; live: boolean; changedAt: number }
export const resumeOffer = () => invoke<ResumeOffer | null>("resume_offer");
export const resumePlay = (o: { device: string; track: Track; positionMs: number }) => invoke<void>("resume_play", { device: o.device, track: o.track, positionMs: o.positionMs });
export const accountDelete = () => invoke<void>("account_delete");
export const setName = (name: string, color: number) => invoke<Settings>("set_name", { name, color });

export const favorites = () => invoke<Track[]>("favorites");
export const favoriteIds = () => invoke<string[]>("favorite_ids");
export const toggleFavorite = (track: Track) => invoke<boolean>("toggle_favorite", { track });
export const addFavorites = (tracks: Track[]) => invoke<void>("add_favorites", { tracks });
export const playlists = () => invoke<PlaylistSummary[]>("playlists");
export const playlistTracks = (pid: number) => invoke<PlaylistTrack[]>("playlist_tracks", { pid });
export const createPlaylist = (name: string) => invoke<number>("create_playlist", { name });
export const renamePlaylist = (pid: number, name: string) => invoke<void>("rename_playlist", { pid, name });
export const deletePlaylist = (pid: number) => invoke<void>("delete_playlist", { pid });
export const addToPlaylist = (pid: number, tracks: Track[]) => invoke<number>("add_to_playlist", { pid, tracks });
export const removePlaylistTrack = (rowId: number) => invoke<void>("remove_playlist_track", { rowId });
export const movePlaylistTrack = (rowId: number, to: number) => invoke<void>("move_playlist_track", { rowId, to });
export const saved = () => invoke<Saved[]>("saved");
export const saveItem = (item: Saved) => invoke<void>("save_item", { item });
export const unsaveItem = (browseId: string) => invoke<void>("unsave_item", { browseId });
export const subscriptions = () => invoke<Subscription[]>("subscriptions");
export const subscribe = (browseId: string, name: string, thumbnail: string) => invoke<void>("subscribe", { browseId, name, thumbnail });
export const unsubscribe = (browseId: string) => invoke<void>("unsubscribe", { browseId });
export const history = (limit = 50) => invoke<HistoryEntry[]>("history", { limit });
export const mostPlayed = (limit = 30) => invoke<Track[]>("most_played", { limit });
export const clearHistory = () => invoke<void>("clear_history");
export const searchLibrary = (query: string) => invoke<Track[]>("search_library", { query });
export const homeShortcuts = () => invoke<{ items: PlayContext[] }>("home_shortcuts");

import type { TogetherStatus } from "./types";
export const togetherHost = () => invoke<string>("together_host");
export const togetherJoin = (uri: string) => invoke<void>("together_join", { uri });
export const togetherLeave = () => invoke<void>("together_leave");
export const togetherStatus = () => invoke<TogetherStatus>("together_status");

export interface DownloadRow { track: Track; state: number; bytes: number; totalBytes: number; itag: number; addedAt: number }
export const downloadTracks = (tracks: Track[]) => invoke<void>("download_tracks", { tracks });
export const downloads = () => invoke<DownloadRow[]>("downloads");
export const deleteDownload = (id: string) => invoke<void>("delete_download", { id });

export interface ImportReport { total: number; found: number; missing: string[] }
export const importCsv = (text: string, playlist: string | null) => invoke<ImportReport>("import_csv", { text, playlist });

export const setDiscord = (enabled: boolean) => invoke<Settings>("set_discord", { enabled });

export interface Personal { forYou: Track[]; discover: Track[]; similarArtists: YtItem[]; mostPlayed: Track[] }
export const homePersonal = () => invoke<Personal>("home_personal");

export const setTrayAndCookies = (tray: boolean, browser: string) => invoke<Settings>("set_tray_and_cookies", { tray, browser });

export interface SourceCfg { id: string; name: string; base: string }
export const sources = () => invoke<SourceCfg[]>("sources");
export const addSource = (url: string) => invoke<SourceCfg>("add_source", { url });
export const removeSource = (id: string) => invoke<void>("remove_source", { id });
export const setPreferSaavn = (enabled: boolean) => invoke<import("./types").Settings>("set_prefer_saavn", { enabled });
export const searchSource = (id: string, query: string) => invoke<Track[]>("search_source", { id, query });
