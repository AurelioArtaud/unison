import type { Locale } from '../i18n';

/** Privacy policy (GDPR), kept as data so both languages stay in step. Update `updated` on every change. */
export const updated = '2026-12-11';

export interface PrivacySection {
  title: string;
  body: string[];
}

export const privacy: Record<Locale, { title: string; lead: string; updatedLabel: string; sections: PrivacySection[] }> = {
  fr: {
    title: 'Politique de confidentialité',
    lead: 'Unison fonctionne sans compte : sans compte, ce que tu écoutes reste sur ton téléphone. Cette page explique ce qui se passe quand tu crées un compte Unison, qui est facultatif.',
    updatedLabel: 'Mise à jour le',
    sections: [
      {
        title: 'Qui est responsable',
        body: [
          'Unison est un projet open source développé par l’équipe Unison. Pour toute question sur tes données, écris à unison@lthb.fr.',
        ],
      },
      {
        title: 'Sans compte',
        body: [
          'L’application garde ta bibliothèque, ton historique, tes téléchargements et ton Wrapped sur ton téléphone. Rien n’est envoyé à l’équipe Unison.',
          'Pour lire la musique, l’application interroge les services que tu utilises (YouTube Music, JioSaavn, une source que tu as ajoutée, des services de paroles). Ces requêtes ne sont pas liées à un compte Unison.',
          'Une session à plusieurs passe directement entre les téléphones (même Wi-Fi, Bluetooth ou Wi-Fi Direct), sans serveur Unison.',
          'Au lancement, l’application demande à GitHub s’il existe une nouvelle version. Sur ordinateur, si tu l’actives, le titre en cours s’affiche dans ton statut Discord.',
        ],
      },
      {
        title: 'Avec un compte Unison',
        body: [
          'Données enregistrées : ton adresse e-mail, ton mot de passe (stocké sous forme chiffrée, jamais lisible), et ce que tu synchronises entre tes appareils : historique d’écoute, favoris, playlists et le titre en cours de lecture.',
          'Pourquoi : uniquement pour retrouver ces données sur ton téléphone et ton ordinateur. Pas de publicité, pas de revente, pas de profilage.',
          'Base légale : l’exécution du service que tu demandes en créant le compte (article 6.1.b du RGPD).',
        ],
      },
      {
        title: 'Où sont les données',
        body: [
          'La base de données et l’authentification sont hébergées par Supabase, dans un centre de données à Paris (Union européenne). Les e-mails de confirmation partent du serveur de messagerie d’o2switch, en France.',
          'Seule l’équipe Unison et ces prestataires techniques, pour faire fonctionner le service, y ont accès.',
        ],
      },
      {
        title: 'Combien de temps',
        body: [
          'Tant que ton compte existe. Quand tu le supprimes, ton compte et toutes les données synchronisées sont effacés tout de suite du serveur. Les copies de sauvegarde de l’hébergeur disparaissent ensuite d’elles-mêmes, en quelques jours.',
        ],
      },
      {
        title: 'Tes droits',
        body: [
          'Tu peux supprimer ton compte à tout moment depuis l’application : Réglages, Compte Unison, Supprimer mon compte.',
          'Tu peux aussi demander l’accès à tes données, leur copie dans un format lisible, leur correction ou leur effacement, ou t’opposer à leur traitement, en écrivant à unison@lthb.fr. Nous répondons sous un mois.',
          'Si tu estimes que tes droits ne sont pas respectés, tu peux saisir la CNIL (cnil.fr).',
        ],
      },
      {
        title: 'Ce site',
        body: [
          'unison.lthb.fr n’utilise ni cookie, ni outil de mesure d’audience. Il passe par Cloudflare, qui voit ton adresse IP le temps de te servir la page.',
        ],
      },
    ],
  },
  en: {
    title: 'Privacy policy',
    lead: 'Unison works without an account: without one, what you listen to stays on your phone. This page explains what happens when you create a Unison account, which is optional.',
    updatedLabel: 'Updated on',
    sections: [
      {
        title: 'Who is responsible',
        body: ['Unison is an open-source project built by the Unison team. For any question about your data, write to unison@lthb.fr.'],
      },
      {
        title: 'Without an account',
        body: [
          'The app keeps your library, history, downloads and Wrapped on your phone. Nothing is sent to the Unison team.',
          'To play music, the app talks to the services you use (YouTube Music, JioSaavn, a source you added, lyrics services). Those requests are not tied to a Unison account.',
          'A group session goes directly between the phones (same Wi-Fi, Bluetooth or Wi-Fi Direct), with no Unison server.',
          'On launch, the app asks GitHub whether a new version exists. On a computer, if you turn it on, the track playing shows in your Discord status.',
        ],
      },
      {
        title: 'With a Unison account',
        body: [
          'Stored data: your email address, your password (stored hashed, never readable), and what you sync between your devices: listening history, favourites, playlists and the track currently playing.',
          'Why: only so you find this data on your phone and your computer. No ads, no resale, no profiling.',
          'Legal basis: performing the service you ask for by creating the account (GDPR article 6(1)(b)).',
        ],
      },
      {
        title: 'Where the data is',
        body: [
          'The database and sign-in are hosted by Supabase, in a data centre in Paris (European Union). Confirmation emails are sent from o2switch’s mail server, in France.',
          'Only the Unison team and these technical providers, to run the service, have access to it.',
        ],
      },
      {
        title: 'How long',
        body: [
          'As long as your account exists. When you delete it, your account and all synced data are erased from the server right away. The host’s backup copies then expire on their own within a few days.',
        ],
      },
      {
        title: 'Your rights',
        body: [
          'You can delete your account at any time in the app: Settings, Compte Unison, Supprimer mon compte.',
          'You can also ask to access your data, get a copy in a readable format, correct or erase it, or object to its processing, by writing to unison@lthb.fr. We answer within a month.',
          'If you think your rights are not respected, you can complain to the CNIL (cnil.fr) or your local data protection authority.',
        ],
      },
      {
        title: 'This website',
        body: ['unison.lthb.fr uses no cookies and no analytics. It goes through Cloudflare, which sees your IP address while serving you the page.'],
      },
    ],
  },
};
