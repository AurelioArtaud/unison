import { gsap } from 'gsap';
import { ScrollTrigger } from 'gsap/ScrollTrigger';
import Lenis from 'lenis';

gsap.registerPlugin(ScrollTrigger);

const EASE = 'expo.out';
let lenis: Lenis | null = null;

export function initMotion() {
  initNav();
  bindToTop();
  // .js-motion is only set when the visitor allows motion (see Base.astro).
  if (!document.documentElement.classList.contains('js-motion')) return;

  // Smooth scroll driven by GSAP's ticker so ScrollTrigger reads the same frame.
  lenis = new Lenis({ lerp: 0.1, anchors: { offset: -72 }, autoRaf: false });
  lenis.on('scroll', ScrollTrigger.update);
  gsap.ticker.add((time) => lenis?.raf(time * 1000));
  gsap.ticker.lagSmoothing(0);

  document.fonts.ready.then(() => {
    // ScrollTriggers are created in page order, top to bottom.
    intro();
    initWall();
    initTogether();
    initLyrics();
    initFeatures();
    initClosing();
    initAmbient();
    window.addEventListener('load', () => ScrollTrigger.refresh());
  });
}

/* The one orchestrated moment: the wall settles while the headline is "sung" word by word. */
function intro() {
  const hero = document.querySelector<HTMLElement>('[data-hero]');
  if (!hero) return;
  const words = hero.querySelectorAll<HTMLElement>('[data-karaoke-hero] .w');
  const tl = gsap.timeline();
  const wall = hero.querySelector('[data-wall]');
  if (wall) tl.fromTo(wall, { opacity: 0, scale: 1.06 }, { opacity: 1, scale: 1, duration: 2.2, ease: 'power3.out' }, 0);
  // Linear inside each word, like a playhead; a short breath between words.
  tl.to(words, { '--p': '140%', duration: 0.42, ease: 'none', stagger: 0.17 }, 0.35);
  tl.fromTo(
    hero.querySelectorAll('[data-reveal="up"]'),
    { autoAlpha: 0, y: 24 },
    { autoAlpha: 1, y: 0, duration: 1, ease: EASE, stagger: 0.08 },
    0.9
  );
}

/* Scrolling out of the hero: the wall straightens and dims while the copy drifts up. */
function initWall() {
  const hero = document.querySelector<HTMLElement>('[data-hero]');
  const wall = hero?.querySelector<HTMLElement>('[data-wall]');
  const plane = hero?.querySelector<HTMLElement>('[data-wall-plane]');
  if (!hero || !wall || !plane) return;

  gsap.fromTo(
    plane,
    { transformPerspective: 1600, rotationX: 30, rotationZ: -14, scale: 1 },
    {
      rotationX: 8,
      rotationZ: -5,
      scale: 1.35,
      opacity: 0.25,
      ease: 'none',
      scrollTrigger: { trigger: hero, start: 'top top', end: 'bottom top', scrub: true },
    }
  );
  const content = hero.querySelector('[data-hero-content]');
  if (content)
    gsap.to(content, { yPercent: -14, opacity: 0, ease: 'none', scrollTrigger: { trigger: hero, start: '40% top', end: 'bottom top', scrub: true } });

  // Columns are CSS animations: pause them while the hero is off-screen.
  new IntersectionObserver(([e]) => wall.classList.toggle('is-paused', !e.isIntersecting)).observe(hero);
}

/* Three phones drift apart, then lock together as you scroll: what the sync engine does. */
function initTogether() {
  const stage = document.querySelector<HTMLElement>('[data-together]');
  if (!stage) return;
  const phones = gsap.utils.toArray<HTMLElement>('[data-phone]', stage);
  const fills = phones.map((p) => p.querySelector<HTMLElement>('[data-phone-fill]')!);
  const gap = stage.querySelector<HTMLElement>('[data-gap]');
  const counter = { ms: 412 };
  const render = () => gap && (gap.textContent = String(Math.round(counter.ms)));

  const build = (scrollTrigger: ScrollTrigger.Vars) => {
    const tl = gsap.timeline({ defaults: { ease: 'power2.inOut' }, scrollTrigger });
    // Every playhead moves forward, but they converge on the same position.
    fills.forEach((fill, i) => {
      const offset = Number(phones[i].dataset.offset ?? 0);
      tl.fromTo(fill, { scaleX: 0.42 + offset }, { scaleX: 0.74 }, 0);
    });
    tl.to(counter, { ms: 8, onUpdate: render }, 0);
    return tl;
  };

  const mm = gsap.matchMedia();
  mm.add('(min-width: 768px)', () => {
    build({ trigger: stage, start: 'top top', end: '+=90%', pin: true, scrub: 0.6 });
  });
  mm.add('(max-width: 767px)', () => {
    build({ trigger: stage, start: 'top 70%', end: 'bottom 45%', scrub: 0.6 });
  });
}

/* The lyrics light up as you scroll through them. */
function initLyrics() {
  const stage = document.querySelector<HTMLElement>('[data-lyrics]');
  const words = stage?.querySelectorAll<HTMLElement>('[data-karaoke-scrub] .w');
  if (!stage || !words?.length) return;

  const mm = gsap.matchMedia();
  mm.add('(min-width: 768px)', () => {
    gsap.to(words, {
      '--p': '140%',
      ease: 'none',
      stagger: 0.5,
      scrollTrigger: { trigger: stage, start: 'top top', end: '+=110%', pin: true, scrub: 0.5 },
    });
  });
  mm.add('(max-width: 767px)', () => {
    gsap.to(words, {
      '--p': '140%',
      ease: 'none',
      stagger: 0.5,
      scrollTrigger: { trigger: '[data-karaoke-scrub]', start: 'top 75%', end: 'bottom 40%', scrub: 0.5 },
    });
  });
}

/* Features: the one matching the scroll position lights up, and its demo shows. */
function initFeatures() {
  const track = document.querySelector<HTMLElement>('[data-features-track]');
  if (!track) return;
  const items = track.querySelectorAll<HTMLElement>('[data-feature]');
  const slots = track.querySelectorAll<HTMLElement>('[data-slot]');
  let current = 0;
  const mm = gsap.matchMedia();
  mm.add('(min-width: 768px)', () => {
    ScrollTrigger.create({
      trigger: track,
      start: 'top top',
      end: 'bottom bottom',
      onUpdate: (self) => {
        const i = Math.min(items.length - 1, Math.floor(self.progress * items.length));
        if (i === current) return;
        current = i;
        items.forEach((el, j) => (el.dataset.on = String(j === i)));
        slots.forEach((el, j) => (el.dataset.on = String(j === i)));
      },
    });
  });
}

/* The closing headline is sung as it comes into view. */
function initClosing() {
  const words = document.querySelectorAll<HTMLElement>('[data-closing] .w');
  if (!words.length) return;
  gsap.to(words, {
    '--p': '140%',
    ease: 'none',
    stagger: 0.5,
    scrollTrigger: { trigger: '[data-closing]', start: 'top 80%', end: 'bottom 45%', scrub: 0.5 },
  });
}

/* The background glows take each section's colours. */
function initAmbient() {
  const root = document.documentElement;
  const moods: Record<string, [string, string]> = {
    top: ['#ff6fb5', '#7fd8ff'],
    ensemble: ['#b36bff', '#7fd8ff'],
    paroles: ['#ff6fb5', '#c9a5ff'],
    fonctions: ['#7fd8ff', '#b36bff'],
    ordinateur: ['#c9a5ff', '#7fd8ff'],
    telecharger: ['#ff6fb5', '#7fd8ff'],
  };
  Object.entries(moods).forEach(([id, [a, b]]) => {
    const section = document.getElementById(id);
    if (!section) return;
    ScrollTrigger.create({
      trigger: section,
      start: 'top 55%',
      end: 'bottom 55%',
      onToggle: (self) => {
        if (self.isActive) gsap.to(root, { '--amb-1': a, '--amb-2': b, duration: 1.4, ease: 'power2.out', overwrite: true });
      },
    });
  });
}

/* Nav: slides away while scrolling down, marks the section in view. */
function initNav() {
  const nav = document.getElementById('nav');
  if (!nav) return;
  let last = window.scrollY;
  window.addEventListener(
    'scroll',
    () => {
      const y = window.scrollY;
      nav.style.transform = y > last && y > 240 ? 'translateY(-110%)' : '';
      last = y;
    },
    { passive: true }
  );

  const links = document.querySelectorAll<HTMLAnchorElement>('[data-nav-link]');
  const byId = new Map<string, HTMLAnchorElement>();
  links.forEach((a) => byId.set(a.hash.slice(1), a));
  const io = new IntersectionObserver(
    (entries) =>
      entries.forEach((entry) => {
        if (!entry.isIntersecting) return;
        links.forEach((a) => (a.dataset.active = 'false'));
        const a = byId.get(entry.target.id);
        if (a) a.dataset.active = 'true';
      }),
    { rootMargin: '-45% 0px -50% 0px' }
  );
  document.querySelectorAll('main section[id]').forEach((s) => io.observe(s));
}

function bindToTop() {
  document.querySelectorAll<HTMLAnchorElement>('[data-to-top]').forEach((a) =>
    a.addEventListener('click', (e) => {
      e.preventDefault();
      if (lenis) lenis.scrollTo(0, { duration: 1.4 });
      else window.scrollTo({ top: 0 });
    })
  );
}
