// Analytics consent for Google Analytics (Consent Mode v2).
// gtag.js starts with analytics_storage denied; it is granted only after "Accept".
// The choice is remembered in localStorage; "Privacy choices" in the footer reopens the banner.
(() => {
  const STORAGE_KEY = "wfc-analytics-consent";
  const banner = document.getElementById("consent");
  if (!banner) return;

  const root = document.documentElement;
  const buttons = banner.querySelectorAll("[data-consent]");
  let opener = null;

  let stored = null;
  try {
    stored = localStorage.getItem(STORAGE_KEY);
  } catch (error) {
    // Storage blocked: the banner still works, the choice just isn't remembered.
  }

  const updateConsent = (value) => {
    if (typeof window.gtag !== "function") return;
    window.gtag("consent", "update", {
      analytics_storage: value === "granted" ? "granted" : "denied",
    });
  };

  // While the banner is open, reserve room at the end of the page and for
  // keyboard scrolling, so it never covers content or the focused control.
  const syncOffset = () => {
    const open = !banner.hidden;
    root.classList.toggle("consent-open", open);
    root.style.setProperty("--consent-offset", open ? `${banner.offsetHeight}px` : "0px");
  };

  const show = () => {
    banner.hidden = false;
    syncOffset();
  };

  const hide = () => {
    banner.hidden = true;
    syncOffset();
    if (opener) {
      opener.focus();
      opener = null;
    }
  };

  if (stored === "granted") {
    updateConsent("granted");
  } else if (stored !== "denied") {
    show();
    if ("ResizeObserver" in window) {
      new ResizeObserver(syncOffset).observe(banner);
    }
  }

  banner.addEventListener("click", (event) => {
    const button = event.target instanceof Element ? event.target.closest("[data-consent]") : null;
    if (!button) return;
    const value = button.getAttribute("data-consent");
    if (value !== "granted" && value !== "denied") return;
    try {
      localStorage.setItem(STORAGE_KEY, value);
    } catch (error) {
      // Ignore: consent is still applied for this page view.
    }
    updateConsent(value);
    hide();
  });

  document.querySelectorAll("[data-consent-open]").forEach((trigger) => {
    trigger.addEventListener("click", () => {
      opener = trigger;
      show();
      if (buttons[0]) buttons[0].focus();
    });
  });
})();
