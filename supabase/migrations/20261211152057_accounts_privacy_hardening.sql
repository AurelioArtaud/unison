-- Privacy (GDPR) and hardening for Unison accounts.

-- 1. Right to erasure: a signed-in user deletes their own account. Their rows go with it
--    (every table references auth.users with on delete cascade).
--    security definer is required to touch auth.users; the function only ever deletes auth.uid().
create function public.delete_my_account() returns void
language plpgsql security definer set search_path = '' as $$
declare
    me uuid := auth.uid();
begin
    if me is null then
        raise exception 'not signed in' using errcode = '42501';
    end if;
    delete from auth.users where id = me;
end;
$$;
revoke execute on function public.delete_my_account() from public, anon;
grant execute on function public.delete_my_account() to authenticated;

-- 2. A phone whose clock runs ahead must not lock a row forever: changed_at is capped at
--    server time + 5 minutes, on the new row and when comparing with rows stored before this fix.
create or replace function public.keep_latest() returns trigger
language plpgsql set search_path = '' as $$
declare
    ceiling constant bigint := (extract(epoch from now()) * 1000)::bigint + 300000;
begin
    new.changed_at := least(new.changed_at, ceiling);
    if tg_op = 'UPDATE' and new.changed_at < least(old.changed_at, ceiling) then
        return null;
    end if;
    new.synced_at := now();
    return new;
end;
$$;
-- Trigger functions run without EXECUTE; nobody needs to call it through the API.
revoke execute on function public.keep_latest() from public, anon, authenticated;

-- 3. Quotas, so one account cannot fill the database. Counters live in a schema the API does not expose.
create schema if not exists private;
revoke all on schema private from public, anon, authenticated;

create table private.play_event_counts (
    user_id uuid   primary key references auth.users (id) on delete cascade,
    total   bigint not null default 0
);

create function private.count_play_events() returns trigger
language plpgsql security definer set search_path = '' as $$
declare
    n bigint;
begin
    if tg_op = 'INSERT' then
        insert into private.play_event_counts as c (user_id, total) values (new.user_id, 1)
        on conflict (user_id) do update set total = c.total + 1
        returning total into n;
        if n > 500000 then
            raise exception 'play history quota reached' using errcode = '54000';
        end if;
        return new;
    end if;
    update private.play_event_counts set total = greatest(total - 1, 0) where user_id = old.user_id;
    return old;
end;
$$;
revoke execute on function private.count_play_events() from public, anon, authenticated;
create trigger count_play_events after insert or delete on public.play_events
    for each row execute function private.count_play_events();

create function private.limit_rows() returns trigger
language plpgsql security definer set search_path = '' as $$
declare
    cap constant bigint := tg_argv[0]::bigint;
    n bigint;
begin
    execute format('select count(*) from %I.%I where user_id = $1', tg_table_schema, tg_table_name) into n using new.user_id;
    if n >= cap then
        raise exception '% quota reached', tg_table_name using errcode = '54000';
    end if;
    return new;
end;
$$;
revoke execute on function private.limit_rows() from public, anon, authenticated;
create trigger limit_rows before insert on public.playlists for each row execute function private.limit_rows('1000');
create trigger limit_rows before insert on public.favorites for each row execute function private.limit_rows('100000');
