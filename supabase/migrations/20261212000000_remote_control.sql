-- Contrôle à distance : les appareils d'un compte se parlent sur un canal temps réel privé, « unison:<id du compte> ».
-- Seul le compte concerné peut y écouter et y écrire. Rien n'est enregistré dans la base.
-- À faire aussi dans le tableau de bord : Realtime > Settings > désactiver « Allow public access ».

create policy "unison : ecouter ses appareils"
on realtime.messages for select to authenticated
using (
    (select realtime.topic()) = 'unison:' || (select auth.uid())::text
    and realtime.messages.extension = 'broadcast'
);

create policy "unison : parler a ses appareils"
on realtime.messages for insert to authenticated
with check (
    (select realtime.topic()) = 'unison:' || (select auth.uid())::text
    and realtime.messages.extension = 'broadcast'
);
