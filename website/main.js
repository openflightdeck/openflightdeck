// OpenFlightDeck – Website. Ohne Abhängigkeiten, ohne externe Requests.
(() => {
  "use strict";

  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  // ---- Kopfzeile: Linie beim Rollen, aktueller Abschnitt ----
  const nav = document.querySelector(".nav");
  const onScroll = () => nav.classList.toggle("is-scrolled", window.scrollY > 8);
  onScroll();
  window.addEventListener("scroll", onScroll, { passive: true });

  const links = new Map();
  document.querySelectorAll('.nav nav a[href^="#"]').forEach((a) => links.set(a.getAttribute("href").slice(1), a));
  const sections = [...links.keys()].map((id) => document.getElementById(id)).filter(Boolean);
  const chapters = [...document.querySelectorAll(".chapter")];

  if ("IntersectionObserver" in window) {
    // Ein schmaler Streifen unter der Kopfzeile entscheidet, welcher Abschnitt gilt.
    const current = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          const link = links.get(entry.target.id);
          if (link) link.classList.toggle("is-current", entry.isIntersecting);
          if (entry.target.classList.contains("chapter")) entry.target.classList.toggle("is-current", entry.isIntersecting);
        });
      },
      { rootMargin: "-30% 0px -65% 0px" }
    );
    new Set([...sections, ...chapters]).forEach((el) => current.observe(el));
  }

  // ---- Bild mit Auswahl: Knöpfe schalten das Bildschirmfoto im Gerät ----
  function setupDemo(root) {
    const images = [...root.querySelectorAll(".screen img[data-key]")];
    const buttons = [...root.querySelectorAll("button[data-key]")];
    const desc = root.querySelector(".demo-desc");
    if (!images.length || !buttons.length) return null;

    function show(key) {
      images.forEach((img) => img.classList.toggle("is-on", img.dataset.key === key));
      buttons.forEach((button) => {
        const on = button.dataset.key === key;
        button.setAttribute("aria-pressed", String(on));
        if (on && desc) desc.textContent = button.querySelector(".tab-d")?.textContent ?? "";
      });
    }

    const initial = buttons.find((b) => b.getAttribute("aria-pressed") === "true") || buttons[0];
    show(initial.dataset.key);

    let timer = null;
    const stop = () => {
      window.clearTimeout(timer);
      timer = null;
    };
    buttons.forEach((button) =>
      button.addEventListener("click", () => {
        stop();
        root.dataset.autoplay = "";
        show(button.dataset.key);
        button.scrollIntoView?.({ block: "nearest", inline: "nearest", behavior: reducedMotion ? "auto" : "smooth" });
      })
    );

    // Der Anflug im Einstieg läuft von selbst durch, bis jemand eine Stufe wählt.
    const interval = Number(root.dataset.autoplay);
    if (interval > 0 && !reducedMotion && "IntersectionObserver" in window) {
      let index = 0;
      let visible = false;
      const group = root.querySelector(".levels, .demo-tabs") || root;
      const tick = () => {
        if (!root.dataset.autoplay || !visible || document.hidden || group.matches(":hover, :focus-within")) {
          timer = window.setTimeout(tick, 900);
          return;
        }
        show(buttons[index].dataset.key);
        const hold = index === buttons.length - 1 ? interval * 1.4 : interval;
        index = (index + 1) % buttons.length;
        timer = window.setTimeout(tick, hold);
      };
      new IntersectionObserver(
        ([entry]) => {
          visible = entry.isIntersecting;
        },
        { threshold: 0.35 }
      ).observe(root);
      timer = window.setTimeout(tick, 1400);
    }
    return { show };
  }
  document.querySelectorAll("[data-demo]").forEach(setupDemo);

  // ---- Vergrößern ----
  const lightbox = document.getElementById("lightbox");
  if (lightbox && typeof lightbox.showModal === "function") {
    const big = lightbox.querySelector("img");
    document.querySelectorAll("[data-zoom]").forEach((trigger) =>
      trigger.addEventListener("click", () => {
        const small = trigger.querySelector("img");
        big.src = trigger.dataset.zoom;
        big.alt = small ? small.alt : "";
        lightbox.showModal();
      })
    );
    lightbox.addEventListener("click", (event) => {
      if (event.target === lightbox) lightbox.close();
    });
  }
})();
