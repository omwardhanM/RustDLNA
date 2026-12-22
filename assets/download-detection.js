(() => {
  const releaseListUrl = "https://github.com/omwardhanM/RustDLNA/releases";
  const assets = {
    "windows-x64": { name: (tag) => `RustDLNA_${tag}_Windows_x86_64.exe`, label: "portable .exe" },
    "windows-arm64": { name: (tag) => `RustDLNA_${tag}_Windows_aarch64.exe`, label: "portable ARM64 .exe" },
    "macos-x64": { name: (tag) => `RustDLNA_${tag}_macOS_x86_64.dmg`, label: "Intel .dmg" },
    "macos-arm64": { name: (tag) => `RustDLNA_${tag}_macOS_aarch64.dmg`, label: "Apple Silicon .dmg" },
    "linux-x64-appimage": { name: (tag) => `RustDLNA_${tag}_x86_64.AppImage`, label: "x86_64 AppImage" },
    "linux-arm64-appimage": { name: (tag) => `RustDLNA_${tag}_aarch64.AppImage`, label: "aarch64 AppImage" },
    "linux-x64-flatpak": { name: (tag) => `RustDLNA_${tag}_Linux_x86_64.flatpak`, label: "x86_64 Flatpak" },
    "linux-arm64-flatpak": { name: (tag) => `RustDLNA_${tag}_Linux_aarch64.flatpak`, label: "aarch64 Flatpak" },
    "sha256sums": { name: () => "SHA256SUMS.txt", label: "SHA-256 checksums" },
  };

  function normalizePlatform(value) {
    const platform = String(value || "").toLowerCase();
    if (/android/.test(platform)) return { id: "unsupported", name: "Android" };
    if (/chrome\s*os|cros/.test(platform)) return { id: "unsupported", name: "ChromeOS" };
    if (/windows|win32|win64/.test(platform)) return { id: "windows", name: "Windows" };
    if (/macos|mac os|darwin|macintel|macppc|mac68k/.test(platform)) return { id: "macos", name: "macOS" };
    if (/linux|x11|ubuntu|fedora/.test(platform)) return { id: "linux", name: "Linux" };
    return null;
  }

  function normalizeArchitecture(architecture, bitness) {
    const value = String(architecture || "").toLowerCase();
    const width = String(bitness || "");
    if (/^(aarch64|arm64)$/.test(value) || (value === "arm" && width === "64")) return "arm64";
    if (/^(x86_64|amd64|x64)$/.test(value) || (value === "x86" && width === "64")) return "x64";
    if (value === "x86" && width === "32") return "x86";
    return null;
  }

  function detectLegacyArchitecture(userAgent, platform) {
    const source = `${userAgent || ""} ${platform || ""}`;
    if (/\b(?:aarch64|arm64)\b/i.test(source)) return "arm64";
    if (/\b(?:x86_64|amd64|x64)\b/i.test(source)) return "x64";
    return null;
  }

  async function detectSystem(navigatorLike = {}) {
    const userAgentData = navigatorLike.userAgentData;
    let platform = normalizePlatform(userAgentData?.platform);
    if (!platform) {
      platform = normalizePlatform(navigatorLike.platform)
        || normalizePlatform(navigatorLike.userAgent);
    }

    let architecture = normalizeArchitecture(
      userAgentData?.architecture,
      userAgentData?.bitness,
    );
    if (!architecture && userAgentData?.getHighEntropyValues) {
      try {
        const hints = await userAgentData.getHighEntropyValues(["architecture", "bitness"]);
        architecture = normalizeArchitecture(hints.architecture, hints.bitness);
      } catch {
        // Fall through to explicit legacy user-agent architecture tokens.
      }
    }
    if (!architecture) {
      architecture = detectLegacyArchitecture(navigatorLike.userAgent, navigatorLike.platform);
    }

    return {
      platform: platform?.id || null,
      platformName: platform?.name || null,
      architecture,
    };
  }

  function assetIdFor(system) {
    if (!system?.platform || !system?.architecture) return null;
    if (system.platform === "windows" && ["x64", "arm64"].includes(system.architecture)) {
      return `windows-${system.architecture}`;
    }
    if (system.platform === "macos" && ["x64", "arm64"].includes(system.architecture)) {
      return `macos-${system.architecture}`;
    }
    if (system.platform === "linux" && ["x64", "arm64"].includes(system.architecture)) {
      return `linux-${system.architecture === "x64" ? "x64" : "arm64"}-appimage`;
    }
    return null;
  }

  function resolveAsset(release, assetId) {
    const descriptor = assets[assetId];
    if (
      !descriptor
      || !release
      || release.draft
      || release.prerelease
      || typeof release.tag_name !== "string"
      || !/^v?[0-9][A-Za-z0-9.+_-]*$/.test(release.tag_name)
      || !Array.isArray(release.assets)
    ) return null;

    const filename = descriptor.name(release.tag_name);
    const matches = release.assets.filter((asset) =>
      asset?.name === filename && asset.state === "uploaded",
    );
    if (matches.length !== 1 || typeof matches[0].browser_download_url !== "string") return null;

    try {
      const url = new URL(matches[0].browser_download_url);
      if (
        url.protocol !== "https:"
        || url.hostname !== "github.com"
        || !url.pathname.endsWith(`/${encodeURIComponent(filename)}`)
      ) return null;
      return url.href;
    } catch {
      return null;
    }
  }

  function packageNameFor(assetId) {
    return assets[assetId]?.label || "";
  }

  window.RustDLNADownloadDetection = Object.freeze({
    assetIdFor,
    detectSystem,
    packageNameFor,
    releaseListUrl,
    resolveAsset,
  });
})();
