(() => {
  const root = document.documentElement;
  const themeButtons = document.querySelectorAll(".theme-toggle");
  const menuButton = document.querySelector(".menu-toggle");
  const nav = document.querySelector(".primary-nav");
  const themeColor = document.querySelector('meta[name="theme-color"]');

  let savedTheme = null;
  try {
    savedTheme = localStorage.getItem("rustdlna-theme");
  } catch {
    // The light default remains available when storage is disabled.
  }

  function applyTheme(theme) {
    root.dataset.theme = theme;
    themeColor?.setAttribute("content", theme === "dark" ? "#0d0f13" : "#f7f5f2");
    themeButtons.forEach((button) => {
      const nextTheme = theme === "dark" ? "light" : "dark";
      const label = nextTheme === "dark" ? "Dark" : "Light";
      button.setAttribute("aria-label", `Switch to ${label.toLowerCase()} theme`);
      button.setAttribute("title", `Switch to ${label.toLowerCase()} theme`);
      const text = button.querySelector(".theme-label");
      if (text) text.textContent = label;
    });
  }

  applyTheme(savedTheme === "dark" ? "dark" : "light");
  themeButtons.forEach((button) => button.addEventListener("click", () => {
    const theme = root.dataset.theme === "dark" ? "light" : "dark";
    root.classList.add("theme-switching");
    applyTheme(theme);
    void root.offsetHeight;
    root.classList.remove("theme-switching");
    try {
      localStorage.setItem("rustdlna-theme", theme);
    } catch {
      // The current page still changes theme even if the preference cannot be saved.
    }
  }));

  function closeMenu() {
    if (!menuButton || !nav) return;
    menuButton.setAttribute("aria-expanded", "false");
    menuButton.setAttribute("aria-label", "Open menu");
    nav.classList.remove("nav-open");
  }

  menuButton?.addEventListener("click", () => {
    const expanded = menuButton.getAttribute("aria-expanded") === "true";
    menuButton.setAttribute("aria-expanded", String(!expanded));
    menuButton.setAttribute("aria-label", expanded ? "Open menu" : "Close menu");
    nav?.classList.toggle("nav-open", !expanded);
  });
  nav?.querySelectorAll("a").forEach((link) => link.addEventListener("click", closeMenu));
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") closeMenu();
  });

  const smartLink = document.querySelector("#smart-download");
  const detectionStatus = document.querySelector("#detection-status");
  const releaseStatus = document.querySelector("#release-status");
  const releaseLinks = document.querySelectorAll(".release-link[data-asset]");
  const smartLabel = smartLink?.querySelector(".smart-download-label");
  const smartHint = smartLink?.querySelector(".smart-download-hint");
  const releaseListUrl = "https://github.com/omwardhanM/RustDLNA/releases";
  const detector = window.RustDLNADownloadDetection;

  function setSmartButton(label, hint) {
    if (smartLabel) smartLabel.textContent = label;
    if (smartHint) smartHint.textContent = hint;
  }

  const RELEASE_CACHE_KEY = "rustdlna-latest-release-v1";
  const RELEASE_CACHE_TTL_MS = 10 * 60 * 1000;

  function isValidRelease(data) {
    return Boolean(
      data
      && !data.draft
      && !data.prerelease
      && typeof data.tag_name === "string"
      && Array.isArray(data.assets),
    );
  }

  function readCachedRelease() {
    try {
      const raw = sessionStorage.getItem(RELEASE_CACHE_KEY);
      if (!raw) return null;
      const entry = JSON.parse(raw);
      if (
        !entry
        || typeof entry.savedAt !== "number"
        || Date.now() - entry.savedAt > RELEASE_CACHE_TTL_MS
        || !isValidRelease(entry.release)
      ) return null;
      return entry.release;
    } catch {
      return null;
    }
  }

  function writeCachedRelease(release) {
    try {
      sessionStorage.setItem(
        RELEASE_CACHE_KEY,
        JSON.stringify({ savedAt: Date.now(), release }),
      );
    } catch {
      // Caching is optional when storage is unavailable.
    }
  }

  async function fetchJsonWithTimeout(url, options = {}, timeoutMs = 8000) {
    let timeoutId;
    try {
      const controller = new AbortController();
      timeoutId = window.setTimeout(() => controller.abort(), timeoutMs);
      const response = await fetch(url, { ...options, signal: controller.signal });
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      return await response.json();
    } finally {
      window.clearTimeout(timeoutId);
    }
  }

  async function loadDownloads() {
    if (releaseLinks.length === 0 && !smartLink) return;

    const system = detector ? await detector.detectSystem(navigator) : null;
    if (!system?.platform) {
      if (detectionStatus) detectionStatus.textContent = "";
      setSmartButton("Download RustDLNA", "Choose a package below");
    } else if (system.platform === "unsupported") {
      if (detectionStatus) detectionStatus.textContent = `${system.platformName} is not supported; desktop packages below.`;
      setSmartButton("Browse releases", "Windows, macOS, and Linux");
    } else if (!system.architecture) {
      if (detectionStatus) detectionStatus.textContent = "";
      setSmartButton("Download RustDLNA", `${system.platformName} packages below`);
    } else if (!detector.assetIdFor(system)) {
      if (detectionStatus) detectionStatus.textContent = "";
      setSmartButton("Browse releases", "Choose a package below");
    } else if (detectionStatus) {
      detectionStatus.textContent = "";
    }

    let release = readCachedRelease();
    let usedFallback = false;

    if (!release) {
      try {
        const apiRelease = await fetchJsonWithTimeout(
          "https://api.github.com/repos/omwardhanM/RustDLNA/releases/latest",
          {
            headers: { Accept: "application/vnd.github+json" },
            credentials: "omit",
          },
          8000,
        );
        if (!isValidRelease(apiRelease)) {
          throw new Error("The latest release is not a published stable release");
        }
        release = apiRelease;
        writeCachedRelease(release);
      } catch {
        try {
          const snapshot = await fetchJsonWithTimeout("assets/latest-release.json", {}, 4000);
          if (isValidRelease(snapshot)) {
            release = snapshot;
            usedFallback = true;
          }
        } catch {
          // Leave static pre-populated hrefs intact.
        }
      }
    }

    if (!release) {
      return;
    }

    let missingPackages = false;
    releaseLinks.forEach((link) => {
      const url = detector.resolveAsset(release, link.dataset.asset);
      if (url) {
        link.href = url;
        link.setAttribute("aria-label", `${link.textContent.trim()}, RustDLNA ${release.tag_name}`);
      } else {
        missingPackages = true;
        link.href = releaseListUrl;
      }
    });

    if (releaseStatus) {
      if (usedFallback) {
        releaseStatus.textContent = release.tag_name;
      } else {
        releaseStatus.textContent = missingPackages
          ? `${release.tag_name} (some links open GitHub Releases)`
          : `${release.tag_name}`;
      }
    }

    const assetId = system?.platform && system?.architecture ? detector.assetIdFor(system) : null;
    const smartUrl = assetId ? detector.resolveAsset(release, assetId) : null;
    if (!smartUrl) {
      setSmartButton("Download RustDLNA", release.tag_name);
      return;
    }

    if (smartLink) {
      smartLink.href = smartUrl;
      const packageName = detector.packageNameFor(assetId);
      setSmartButton(
        `Download for ${system.platformName}`,
        `${packageName} · ${release.tag_name}`,
      );
      smartLink.setAttribute(
        "aria-label",
        `Download RustDLNA for ${system.platformName} ${system.architecture}, ${packageName}, release ${release.tag_name}`,
      );
    }
  }

  const copyStatus = document.querySelector("#copy-status");
  const copyTimers = new WeakMap();
  document.querySelectorAll(".copy-button[data-copy-target]").forEach((button) => {
    button.addEventListener("click", async () => {
      const command = document.getElementById(button.dataset.copyTarget);
      if (!command) {
        if (copyStatus) copyStatus.textContent = "Could not find the install command to copy.";
        return;
      }
      const text = command.textContent.trim();
      const label = button.dataset.copyLabel || "Install command";
      const prevTimer = copyTimers.get(button);
      if (prevTimer) window.clearTimeout(prevTimer);

      try {
        const writeText = navigator.clipboard?.writeText;
        if (typeof writeText !== "function") throw new Error("Clipboard API unavailable");
        await writeText.call(navigator.clipboard, text);
        button.textContent = "Copied!";
        button.classList.remove("button-secondary");
        button.classList.add("button-success");
        button.setAttribute("aria-label", `${label} copied`);
        if (copyStatus) copyStatus.textContent = `${label} copied to the clipboard.`;
        copyTimers.set(button, window.setTimeout(() => {
          button.textContent = "Copy";
          button.classList.remove("button-success");
          button.classList.add("button-secondary");
          button.removeAttribute("aria-label");
        }, 1600));
      } catch {
        let selected = false;
        try {
          const selection = window.getSelection();
          if (selection) {
            const range = document.createRange();
            range.selectNodeContents(command);
            selection.removeAllRanges();
            selection.addRange(range);
            command.focus({ preventScroll: true });
            selected = true;
          }
        } catch {
          selected = false;
        }
        button.textContent = selected ? "Selected" : "Copy";
        button.setAttribute(
          "aria-label",
          selected ? `${label} selected for manual copying` : `${label} could not be copied`,
        );
        if (copyStatus) {
          copyStatus.textContent = selected
            ? "Clipboard unavailable. The command is selected; press Ctrl+C or Command+C to copy."
            : "Clipboard unavailable. Select the command text and copy it manually.";
        }
      }
    });
  });

  // Sliding active tab indicator for header segmented nav
  const tabBar = document.querySelector("[data-sliding-tabs]");
  const indicator = tabBar?.querySelector(".nav-tab-indicator");
  const tabLinks = tabBar ? Array.from(tabBar.querySelectorAll("a")) : [];

  if (tabBar && indicator && tabLinks.length > 0) {
    let activeTab = tabLinks.find((a) => a.hasAttribute("aria-current") || a.classList.contains("is-active")) || tabLinks[0];
    let suppressScrollSpy = false;
    let scrollTimer = null;

    function moveIndicator(target) {
      if (!target) {
        indicator.style.opacity = "0";
        return;
      }
      const barRect = tabBar.getBoundingClientRect();
      const rect = target.getBoundingClientRect();
      if (rect.width === 0) return;
      const offset = rect.left - barRect.left - tabBar.clientLeft;
      indicator.style.width = `${rect.width}px`;
      indicator.style.transform = `translateX(${offset}px)`;
      indicator.style.opacity = "1";
    }

    function setActiveTab(target) {
      if (!target || target === activeTab) {
        moveIndicator(target);
        return;
      }
      tabLinks.forEach((link) => link.classList.remove("is-active"));
      target.classList.add("is-active");
      activeTab = target;
      moveIndicator(target);
    }

    // Initial position without transition, then enable smooth sliding
    moveIndicator(activeTab);
    window.requestAnimationFrame(() => {
      window.requestAnimationFrame(() => {
        tabBar.classList.add("is-ready");
      });
    });

    window.addEventListener("resize", () => moveIndicator(activeTab));
    document.fonts?.ready?.then(() => moveIndicator(activeTab));

    tabLinks.forEach((link) => {
      link.addEventListener("click", () => {
        const href = link.getAttribute("href") || "";
        if (href.startsWith("#")) {
          setActiveTab(link);
          suppressScrollSpy = true;
          window.clearTimeout(scrollTimer);
          scrollTimer = window.setTimeout(() => {
            suppressScrollSpy = false;
          }, 700);
        } else {
          // Cross-page navigation: slide indicator briefly toward clicked tab
          setActiveTab(link);
        }
      });
    });

    // On the landing page, keep active tab synced with scroll position
    const isDocsPage = document.body.classList.contains("docs-page");
    if (!isDocsPage) {
      const sections = tabLinks
        .map((link) => {
          const href = link.getAttribute("href") || "";
          if (!href.startsWith("#")) return null;
          const el = document.querySelector(href);
          return el ? { link, el, id: href.slice(1) } : null;
        })
        .filter(Boolean);

      function updateFromScroll() {
        if (suppressScrollSpy || sections.length === 0) return;
        const nearBottom =
          window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 40;
        if (nearBottom) {
          setActiveTab(sections[sections.length - 1].link);
          return;
        }
        const probeY = window.scrollY + 180;
        let current = sections[0];
        for (const item of sections) {
          if (item.el.offsetTop <= probeY) current = item;
        }
        setActiveTab(current.link);
      }

      window.addEventListener("scroll", updateFromScroll, { passive: true });
      if (window.location.hash) {
        const matched = sections.find((s) => `#${s.id}` === window.location.hash);
        if (matched) setActiveTab(matched.link);
      } else {
        updateFromScroll();
      }
    }
  }

  // Docs page: reading progress bar + active sidebar scroll spy
  const docsProgress = document.querySelector("#docs-progress");
  const sidebarNav = document.querySelector("#docs-sidebar-nav");
  if (docsProgress || sidebarNav) {
    const sidebarLinks = sidebarNav ? Array.from(sidebarNav.querySelectorAll("a[href^='#']")) : [];
    const docSections = sidebarLinks
      .map((link) => {
        const el = document.querySelector(link.getAttribute("href"));
        return el ? { link, el } : null;
      })
      .filter(Boolean);

    let activeSidebarLink = sidebarLinks[0] || null;

    function setSidebarActive(link) {
      if (!link || link === activeSidebarLink) return;
      sidebarLinks.forEach((l) => l.classList.remove("is-active"));
      link.classList.add("is-active");
      activeSidebarLink = link;
    }

    function updateDocsScroll() {
      const scrollable = Math.max(0, document.documentElement.scrollHeight - window.innerHeight);
      if (docsProgress) {
        const ratio = scrollable > 0 ? Math.min(1, Math.max(0, window.scrollY / scrollable)) : 0;
        docsProgress.style.transform = `scaleX(${ratio.toFixed(4)})`;
      }
      if (docSections.length > 0) {
        if (window.scrollY + window.innerHeight >= document.documentElement.scrollHeight - 40) {
          setSidebarActive(docSections[docSections.length - 1].link);
          return;
        }
        const probeY = window.scrollY + 130;
        let current = docSections[0];
        for (const item of docSections) {
          if (item.el.offsetTop <= probeY) current = item;
        }
        setSidebarActive(current.link);
      }
    }

    sidebarLinks.forEach((link) => {
      link.addEventListener("click", () => setSidebarActive(link));
    });
    window.addEventListener("scroll", updateDocsScroll, { passive: true });
    window.addEventListener("resize", updateDocsScroll);
    updateDocsScroll();
  }

  loadDownloads();
})();
