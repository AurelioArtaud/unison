-- Comptes Unison : historique, favoris, playlists et reprise de lecture entre le téléphone et le PC.
-- Chaque ligne appartient à un compte, et la sécurité au niveau des lignes (RLS) empêche de voir celles des autres.

-- Historique : une ligne par écoute, jamais modifiée. (device, seq) évite les doublons, comme dans l'app Android.
create table public.play_events (
    user_id     uuid   not null default auth.uid() references auth.users (id) on delete cascade,
    device      text   not null check (device ~ '^[A-Za-z0-9_-]{1,64}$'),
    seq         bigint not null check (seq > 0),
    track_id    text   not null check (char_length(track_id) between 1 and 128),
    title       text   not null check (char_length(title) <= 300),
    artist      text   not null check (char_length(artist) <= 300),
    album       text   not null default '' check (char_length(album) <= 300),
    cover       text   not null default '' check (char_length(cover) <= 600),
    duration_ms bigint not null default 0 check (duration_ms between 0 and 86400000),
    played_at   bigint not null check (played_at > 0),
    synced_at   timestamptz not null default now(),
    primary key (user_id, device, seq)
);
create index play_events_synced on public.play_events (user_id, synced_at);

-- Favoris : un retrait garde la ligne avec deleted = true, pour que l'autre appareil l'apprenne.
-- changed_at est l'heure du changement sur l'appareil (ms) : le plus récent gagne.
create table public.favorites (
    user_id     uuid    not null default auth.uid() references auth.users (id) on delete cascade,
    track_id    text    not null check (char_length(track_id) between 1 and 128),
    title       text    not null check (char_length(title) <= 300),
    artist      text    not null check (char_length(artist) <= 300),
    album       text    not null default '' check (char_length(album) <= 300),
    cover       text    not null default '' check (char_length(cover) <= 600),
    duration_ms bigint  not null default 0 check (duration_ms between 0 and 86400000),
    explicit    boolean not null default false,
    added_at    bigint  not null,
    deleted     boolean not null default false,
    changed_at  bigint  not null,
    synced_at   timestamptz not null default now(),
    primary key (user_id, track_id)
);
create index favorites_synced on public.favorites (user_id, synced_at);

-- Playlists : les titres sont gardés dans l'ordre, dans la ligne de la playlist.
create table public.playlists (
    user_id    uuid    not null default auth.uid() references auth.users (id) on delete cascade,
    id         uuid    not null,
    name       text    not null check (char_length(name) <= 300),
    tracks     jsonb   not null default '[]' check (jsonb_typeof(tracks) = 'array' and pg_column_size(tracks) <= 2000000),
    created_at bigint  not null,
    deleted    boolean not null default false,
    changed_at bigint  not null,
    synced_at  timestamptz not null default now(),
    primary key (user_id, id)
);
create index playlists_synced on public.playlists (user_id, synced_at);

-- Reprise de lecture : une seule ligne par compte, le dernier appareil qui a joué quelque chose.
create table public.playback_state (
    user_id     uuid    not null default auth.uid() references auth.users (id) on delete cascade,
    device      text    not null check (device ~ '^[A-Za-z0-9_-]{1,64}$'),
    device_name text    not null default '' check (char_length(device_name) <= 64),
    track       jsonb   not null check (jsonb_typeof(track) = 'object' and pg_column_size(track) <= 4000),
    position_ms bigint  not null default 0 check (position_ms >= 0),
    playing     boolean not null default false,
    changed_at  bigint  not null,
    synced_at   timestamptz not null default now(),
    primary key (user_id)
);

-- Date synced_at côté serveur, et ignore une modification plus ancienne que celle déjà enregistrée.
create function public.keep_latest() returns trigger
language plpgsql set search_path = '' as $$
begin
    if tg_op = 'UPDATE' and new.changed_at < old.changed_at then
        return null;
    end if;
    new.synced_at := now();
    return new;
end;
$$;

create trigger keep_latest before insert or update on public.favorites      for each row execute function public.keep_latest();
create trigger keep_latest before insert or update on public.playlists      for each row execute function public.keep_latest();
create trigger keep_latest before insert or update on public.playback_state for each row execute function public.keep_latest();

alter table public.play_events    enable row level security;
alter table public.favorites      enable row level security;
alter table public.playlists      enable row level security;
alter table public.playback_state enable row level security;

create policy own_rows on public.play_events    for all to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id);
create policy own_rows on public.favorites      for all to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id);
create policy own_rows on public.playlists      for all to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id);
create policy own_rows on public.playback_state for all to authenticated using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id);

-- Rien pour les visiteurs non connectés.
revoke all on public.play_events, public.favorites, public.playlists, public.playback_state from anon, authenticated;
grant select, insert, delete         on public.play_events to authenticated;
grant select, insert, update, delete on public.favorites, public.playlists, public.playback_state to authenticated;
