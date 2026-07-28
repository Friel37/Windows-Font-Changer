"""SysFont — change system fonts for desktop, Explorer, menus, and more."""

from __future__ import annotations

import sys
import tkinter as tk
from pathlib import Path
from tkinter import messagebox
from typing import Callable

import customtkinter as ctk

import font_service as fs


def _resource_path(name: str) -> Path:
    """Resolve a bundled data file for source runs and PyInstaller onefile."""
    if getattr(sys, "frozen", False) and hasattr(sys, "_MEIPASS"):
        return Path(sys._MEIPASS) / name
    return Path(__file__).resolve().parent / name


THEME_PATH = _resource_path("theme.json")
ctk.set_appearance_mode("Light")
ctk.set_default_color_theme(str(THEME_PATH))

# Palette helpers — (light, dark)
ACCENT = ("#0f766e", "#14b8a6")
MUTED = ("#6b7280", "#9ca3af")
LINE = ("#dde1e6", "#2c3238")
SIDEBAR = ("#ffffff", "#1a1d21")
SURFACE = ("#f0f2f4", "#121417")
SOFT = ("#f7f8f9", "#22262b")

PREVIEW_SAMPLE = (
    "The quick brown fox jumps over the lazy dog\n"
    "ABCDEFGHIJKLMNOPQRSTUVWXYZ  0123456789\n"
    "File Explorer · Desktop · Status Bar · Menus"
)

ELEMENT_KEYS = [
    ("caption", "Title bars"),
    ("sm_caption", "Palette titles"),
    ("menu", "Menus"),
    ("message", "Message boxes"),
    ("status", "Status bar"),
    ("icon", "Desktop icons"),
]

NAV_ITEMS = [
    ("elements", "Elements"),
    ("system", "System UI"),
    ("backup", "Backup"),
]


def primary_btn(master, text: str, command, **kwargs) -> ctk.CTkButton:
    return ctk.CTkButton(
        master,
        text=text,
        command=command,
        height=36,
        corner_radius=6,
        font=ctk.CTkFont(size=13, weight="bold"),
        **kwargs,
    )


def ghost_btn(master, text: str, command, **kwargs) -> ctk.CTkButton:
    return ctk.CTkButton(
        master,
        text=text,
        command=command,
        height=36,
        corner_radius=6,
        fg_color="transparent",
        border_width=1,
        border_color=LINE,
        text_color=("#111827", "#e5e7eb"),
        hover_color=SOFT,
        font=ctk.CTkFont(size=13),
        **kwargs,
    )


def section_label(master, text: str) -> ctk.CTkLabel:
    return ctk.CTkLabel(
        master,
        text=text.upper(),
        font=ctk.CTkFont(size=11, weight="bold"),
        text_color=MUTED,
        anchor="w",
    )


class FontCombo(ctk.CTkFrame):
    """Searchable font picker with a scrollable filtered dropdown."""

    def __init__(
        self,
        master,
        fonts: list[str],
        *,
        width: int = 240,
        command: Callable[[str], None] | None = None,
        **kwargs,
    ) -> None:
        super().__init__(master, fg_color="transparent", **kwargs)
        self._fonts = fonts
        self._command = command
        self._popup: tk.Toplevel | None = None
        self._listbox: tk.Listbox | None = None
        self._suppress_filter = False

        self.grid_columnconfigure(0, weight=1)

        self._entry = ctk.CTkEntry(self, width=max(40, width - 36), height=36, corner_radius=6)
        self._entry.grid(row=0, column=0, sticky="ew")
        self._entry.bind("<KeyRelease>", self._on_type)
        self._entry.bind("<Down>", self._on_arrow_down)
        self._entry.bind("<Return>", self._on_enter)
        self._entry.bind("<Escape>", lambda _e: self._close_popup())
        self._entry.bind("<FocusOut>", self._on_focus_out)

        self._button = ctk.CTkButton(
            self,
            text="▾",
            width=36,
            height=36,
            corner_radius=6,
            fg_color=SOFT,
            hover_color=LINE,
            text_color=("#111827", "#e5e7eb"),
            command=self._toggle_popup,
        )
        self._button.grid(row=0, column=1, padx=(6, 0))

    def get(self) -> str:
        return self._entry.get().strip()

    def set(self, value: str) -> None:
        self._suppress_filter = True
        try:
            self._entry.delete(0, "end")
            self._entry.insert(0, value)
        finally:
            self._suppress_filter = False

    def _filtered(self, query: str | None = None) -> list[str]:
        q = (query if query is not None else self.get()).casefold()
        if not q:
            return list(self._fonts)
        return [f for f in self._fonts if q in f.casefold()]

    def _on_type(self, _event=None) -> None:
        if self._suppress_filter:
            return
        self._open_popup(filter_text=self.get())
        if self._command:
            self._command(self.get())

    def _on_arrow_down(self, _event=None):
        self._open_popup(filter_text=self.get())
        if self._listbox is not None and self._listbox.size() > 0:
            self._listbox.focus_set()
            self._listbox.selection_clear(0, "end")
            self._listbox.selection_set(0)
            self._listbox.activate(0)
        return "break"

    def _on_enter(self, _event=None):
        if self._listbox is not None and self._listbox.curselection():
            self._select_index(self._listbox.curselection()[0])
        else:
            matches = self._filtered()
            if len(matches) == 1:
                self.set(matches[0])
                self._close_popup()
                if self._command:
                    self._command(matches[0])
            else:
                self._close_popup()
        return "break"

    def _on_focus_out(self, _event=None) -> None:
        self.after(150, self._close_if_focus_lost)

    def _close_if_focus_lost(self) -> None:
        if self._popup is None:
            return
        focused = self.focus_get()
        if focused is None:
            self._close_popup()
            return
        widgets = {self, self._entry, self._button, self._popup, self._listbox}
        try:
            if focused in widgets or str(focused).startswith(str(self._popup)):
                return
        except tk.TclError:
            pass
        self._close_popup()

    def _toggle_popup(self) -> None:
        if self._popup is not None:
            self._close_popup()
        else:
            self._open_popup(filter_text=self.get())

    def _open_popup(self, filter_text: str = "") -> None:
        matches = self._filtered(filter_text)
        if self._popup is None:
            self._popup = tk.Toplevel(self)
            self._popup.withdraw()
            self._popup.overrideredirect(True)
            self._popup.attributes("-topmost", True)

            appearance = ctk.get_appearance_mode()
            if appearance == "Light":
                bg, fg, sel_bg, sel_fg, border = "#ffffff", "#111827", "#0f766e", "#ffffff", "#dde1e6"
            else:
                bg, fg, sel_bg, sel_fg, border = "#1a1d21", "#e5e7eb", "#14b8a6", "#042f2e", "#2c3238"

            frame = tk.Frame(
                self._popup, bd=0, relief="flat", bg=bg,
                highlightbackground=border, highlightthickness=1,
            )
            frame.pack(fill="both", expand=True)

            scrollbar = tk.Scrollbar(frame, orient="vertical", bg=bg, troughcolor=bg, highlightthickness=0)
            self._listbox = tk.Listbox(
                frame,
                height=12,
                activestyle="none",
                exportselection=False,
                bg=bg,
                fg=fg,
                selectbackground=sel_bg,
                selectforeground=sel_fg,
                highlightthickness=0,
                borderwidth=0,
                relief="flat",
                font=("Segoe UI", 11),
                yscrollcommand=scrollbar.set,
            )
            scrollbar.config(command=self._listbox.yview)
            scrollbar.pack(side="right", fill="y")
            self._listbox.pack(side="left", fill="both", expand=True)

            self._listbox.bind("<ButtonRelease-1>", self._on_list_click)
            self._listbox.bind("<Return>", lambda _e: self._on_enter())
            self._listbox.bind("<Escape>", lambda _e: self._close_popup())
            self._listbox.bind("<Double-Button-1>", lambda _e: self._on_enter())

            self.update_idletasks()
            x = self.winfo_rootx()
            y = self.winfo_rooty() + self.winfo_height()
            width = max(self.winfo_width(), 240)
            self._popup.geometry(f"{width}x280+{x}+{y}")
            self._popup.deiconify()
            self._popup.lift()

        assert self._listbox is not None
        self._listbox.delete(0, "end")
        for name in matches:
            self._listbox.insert("end", name)
        if matches:
            q = filter_text.casefold()
            idx = 0
            for i, name in enumerate(matches):
                if name.casefold() == q:
                    idx = i
                    break
                if name.casefold().startswith(q):
                    idx = i
                    break
            self._listbox.selection_clear(0, "end")
            self._listbox.selection_set(idx)
            self._listbox.see(idx)

    def _on_list_click(self, _event=None) -> None:
        if self._listbox is None or not self._listbox.curselection():
            return
        self._select_index(self._listbox.curselection()[0])

    def _select_index(self, index: int) -> None:
        if self._listbox is None:
            return
        value = self._listbox.get(index)
        self.set(value)
        self._close_popup()
        if self._command:
            self._command(value)

    def _close_popup(self) -> None:
        if self._popup is not None:
            try:
                self._popup.destroy()
            except tk.TclError:
                pass
        self._popup = None
        self._listbox = None


class FontApp(ctk.CTk):
    def __init__(self) -> None:
        super().__init__()
        self.title("SysFont")
        self.geometry("1080x720")
        self.minsize(960, 640)
        self.after(250, self._apply_window_icon)

        self.fonts = fs.list_installed_fonts()
        self.element_vars: dict[str, dict] = {}
        self._snapshot_paths: dict[str, str] = {}
        self._nav_buttons: dict[str, ctk.CTkButton] = {}
        self._pages: dict[str, ctk.CTkFrame] = {}
        self._current_page = "elements"

        self._build()
        self._show_page("elements")
        self._load_current()
        self._refresh_backup_status()
        try:
            fs.ensure_original_backup()
            self._refresh_backup_status()
        except OSError:
            pass

    def _apply_window_icon(self) -> None:
        icon = _resource_path("sysfont.ico")
        if not icon.exists():
            return
        try:
            self.iconbitmap(str(icon))
        except tk.TclError:
            pass

    # ── shell ──────────────────────────────────────────────────────────

    def _build(self) -> None:
        self.grid_columnconfigure(1, weight=1)
        self.grid_rowconfigure(0, weight=1)

        self._build_sidebar()

        self.content = ctk.CTkFrame(self, fg_color=SURFACE, corner_radius=0)
        self.content.grid(row=0, column=1, sticky="nsew")
        self.content.grid_columnconfigure(0, weight=1)
        self.content.grid_rowconfigure(0, weight=1)

        for key, builder in (
            ("elements", self._build_elements_page),
            ("system", self._build_system_page),
            ("backup", self._build_backup_page),
        ):
            page = ctk.CTkFrame(self.content, fg_color="transparent", corner_radius=0)
            page.grid(row=0, column=0, sticky="nsew")
            page.grid_columnconfigure(0, weight=1)
            page.grid_rowconfigure(1, weight=1)
            builder(page)
            self._pages[key] = page

    def _build_sidebar(self) -> None:
        side = ctk.CTkFrame(self, width=220, fg_color=SIDEBAR, corner_radius=0)
        side.grid(row=0, column=0, sticky="nsw")
        side.grid_propagate(False)
        side.grid_rowconfigure(4, weight=1)

        # Brand
        brand = ctk.CTkFrame(side, fg_color="transparent")
        brand.grid(row=0, column=0, sticky="ew", padx=20, pady=(28, 24))
        ctk.CTkLabel(
            brand,
            text="SysFont",
            font=ctk.CTkFont(size=20, weight="bold"),
            anchor="w",
        ).pack(anchor="w")
        ctk.CTkLabel(
            brand,
            text="Windows system type",
            font=ctk.CTkFont(size=12),
            text_color=MUTED,
            anchor="w",
        ).pack(anchor="w", pady=(2, 0))

        # Nav
        nav = ctk.CTkFrame(side, fg_color="transparent")
        nav.grid(row=1, column=0, sticky="ew", padx=12)
        for i, (key, label) in enumerate(NAV_ITEMS):
            btn = ctk.CTkButton(
                nav,
                text=f"  {label}",
                anchor="w",
                height=40,
                corner_radius=6,
                fg_color="transparent",
                text_color=("#374151", "#d1d5db"),
                hover_color=SOFT,
                font=ctk.CTkFont(size=14),
                command=lambda k=key: self._show_page(k),
            )
            btn.grid(row=i, column=0, sticky="ew", pady=2)
            self._nav_buttons[key] = btn

        # Divider
        ctk.CTkFrame(side, height=1, fg_color=LINE).grid(row=2, column=0, sticky="ew", padx=20, pady=16)

        # Theme
        theme_wrap = ctk.CTkFrame(side, fg_color="transparent")
        theme_wrap.grid(row=3, column=0, sticky="w", padx=20)
        self.mode_toggle = ctk.CTkSegmentedButton(
            theme_wrap,
            values=["☀", "☾"],
            command=self._set_appearance,
            width=88,
            height=34,
            corner_radius=6,
            font=ctk.CTkFont(size=15),
        )
        self.mode_toggle.set("☀")
        self.mode_toggle.pack(anchor="w")

        # Footer status
        foot = ctk.CTkFrame(side, fg_color="transparent")
        foot.grid(row=5, column=0, sticky="sew", padx=20, pady=(0, 24))

        admin = fs.is_admin()
        status = "Administrator" if admin else "Standard user"
        color = ("#059669", "#34d399") if admin else ("#d97706", "#fbbf24")
        self.admin_label = ctk.CTkLabel(
            foot,
            text=status,
            font=ctk.CTkFont(size=12, weight="bold"),
            text_color=color,
            anchor="w",
        )
        self.admin_label.pack(anchor="w")

        if not admin:
            ghost_btn(foot, "Run as admin", self._elevate, width=160).pack(anchor="w", pady=(10, 0))

    def _show_page(self, key: str) -> None:
        self._current_page = key
        for name, page in self._pages.items():
            if name == key:
                page.tkraise()
        for name, btn in self._nav_buttons.items():
            if name == key:
                btn.configure(fg_color=SOFT, text_color=ACCENT, font=ctk.CTkFont(size=14, weight="bold"))
            else:
                btn.configure(
                    fg_color="transparent",
                    text_color=("#374151", "#d1d5db"),
                    font=ctk.CTkFont(size=14),
                )

    def _page_header(self, parent: ctk.CTkFrame, title: str, subtitle: str) -> None:
        head = ctk.CTkFrame(parent, fg_color="transparent")
        head.grid(row=0, column=0, sticky="ew", padx=36, pady=(32, 8))
        head.grid_columnconfigure(0, weight=1)
        ctk.CTkLabel(
            head,
            text=title,
            font=ctk.CTkFont(size=28, weight="bold"),
            anchor="w",
        ).grid(row=0, column=0, sticky="w")
        ctk.CTkLabel(
            head,
            text=subtitle,
            font=ctk.CTkFont(size=13),
            text_color=MUTED,
            anchor="w",
        ).grid(row=1, column=0, sticky="w", pady=(4, 0))

    # ── Elements ───────────────────────────────────────────────────────

    def _build_elements_page(self, parent: ctk.CTkFrame) -> None:
        self._page_header(
            parent,
            "Elements",
            "Title bars, menus, desktop icons, and other classic chrome.",
        )

        body = ctk.CTkFrame(parent, fg_color="transparent")
        body.grid(row=1, column=0, sticky="nsew", padx=36, pady=(12, 28))
        body.grid_columnconfigure(0, weight=3)
        body.grid_columnconfigure(1, weight=2)
        body.grid_rowconfigure(1, weight=1)

        # Quick apply strip
        quick = ctk.CTkFrame(body, fg_color=SIDEBAR, corner_radius=10)
        quick.grid(row=0, column=0, columnspan=2, sticky="ew", pady=(0, 16))
        quick.grid_columnconfigure(1, weight=1)

        section_label(quick, "Apply to all").grid(row=0, column=0, columnspan=4, sticky="w", padx=20, pady=(16, 8))

        self.all_font = FontCombo(quick, self.fonts, width=280)
        self.all_font.grid(row=1, column=0, padx=(20, 10), pady=(0, 18), sticky="w")
        if "Segoe UI" in self.fonts:
            self.all_font.set("Segoe UI")
        elif self.fonts:
            self.all_font.set(self.fonts[0])

        size_box = ctk.CTkFrame(quick, fg_color="transparent")
        size_box.grid(row=1, column=1, sticky="w", pady=(0, 18))
        self.all_size = ctk.CTkEntry(size_box, width=64, height=36, justify="right", corner_radius=6)
        self.all_size.insert(0, "9")
        self.all_size.pack(side="left")
        ctk.CTkLabel(size_box, text="pt", text_color=MUTED).pack(side="left", padx=(8, 0))

        primary_btn(quick, "Apply all", self._apply_all_elements, width=120).grid(
            row=1, column=2, padx=(10, 20), pady=(0, 18), sticky="e"
        )

        # Element list
        left = ctk.CTkFrame(body, fg_color=SIDEBAR, corner_radius=10)
        left.grid(row=1, column=0, sticky="nsew", padx=(0, 10))
        left.grid_columnconfigure(0, weight=1)

        section_label(left, "Per element").grid(row=0, column=0, sticky="w", padx=20, pady=(18, 10))

        for i, (key, label) in enumerate(ELEMENT_KEYS):
            row = ctk.CTkFrame(left, fg_color="transparent")
            row.grid(row=i + 1, column=0, sticky="ew", padx=16, pady=6)
            row.grid_columnconfigure(1, weight=1)

            ctk.CTkLabel(row, text=label, width=120, anchor="w", font=ctk.CTkFont(size=13)).grid(
                row=0, column=0, padx=(4, 8)
            )
            face = FontCombo(
                row, self.fonts, width=220,
                command=lambda _v, k=key: self._on_element_change(k),
            )
            face.grid(row=0, column=1, sticky="ew")

            size = ctk.CTkEntry(row, width=56, height=36, justify="right", corner_radius=6)
            size.insert(0, "9")
            size.bind("<KeyRelease>", lambda _e, k=key: self._on_element_change(k))
            size.grid(row=0, column=2, padx=(10, 4))
            ctk.CTkLabel(row, text="pt", text_color=MUTED, width=24).grid(row=0, column=3)

            self.element_vars[key] = {"face": face, "size": size}

        actions = ctk.CTkFrame(left, fg_color="transparent")
        actions.grid(row=len(ELEMENT_KEYS) + 1, column=0, sticky="ew", padx=20, pady=(14, 20))
        primary_btn(actions, "Apply selected", self._apply_elements, width=150).pack(side="left", padx=(0, 8))
        ghost_btn(actions, "Reload", self._load_current, width=100).pack(side="left")

        # Preview stage
        right = ctk.CTkFrame(body, fg_color=SIDEBAR, corner_radius=10)
        right.grid(row=1, column=1, sticky="nsew", padx=(10, 0))
        right.grid_columnconfigure(0, weight=1)
        right.grid_rowconfigure(1, weight=1)

        section_label(right, "Preview").grid(row=0, column=0, sticky="w", padx=20, pady=(18, 10))

        self.preview = ctk.CTkTextbox(
            right,
            font=ctk.CTkFont(family="Segoe UI", size=18),
            wrap="word",
            corner_radius=8,
            border_width=0,
        )
        self.preview.grid(row=1, column=0, sticky="nsew", padx=20, pady=(0, 12))
        self.preview.insert("1.0", PREVIEW_SAMPLE)
        self.preview.configure(state="disabled")

        self.preview_target = ctk.CTkOptionMenu(
            right,
            values=[label for _, label in ELEMENT_KEYS],
            height=36,
            corner_radius=6,
            command=self._update_preview,
        )
        self.preview_target.grid(row=2, column=0, sticky="ew", padx=20, pady=(0, 20))
        self.preview_target.set("Menus")

    # ── System UI ──────────────────────────────────────────────────────

    def _build_system_page(self, parent: ctk.CTkFrame) -> None:
        self._page_header(
            parent,
            "System UI",
            "Replace Segoe UI across Explorer and shell chrome. Requires admin + sign-out.",
        )

        body = ctk.CTkFrame(parent, fg_color="transparent")
        body.grid(row=1, column=0, sticky="nsew", padx=36, pady=(12, 28))
        body.grid_columnconfigure(0, weight=1)

        card = ctk.CTkFrame(body, fg_color=SIDEBAR, corner_radius=10)
        card.grid(row=0, column=0, sticky="ew")
        card.grid_columnconfigure(0, weight=1)

        ctk.CTkLabel(
            card,
            text="Segoe UI substitute",
            font=ctk.CTkFont(size=18, weight="bold"),
            anchor="w",
        ).grid(row=0, column=0, sticky="w", padx=24, pady=(24, 6))

        ctk.CTkLabel(
            card,
            text=(
                "Clears Segoe UI registry font entries and maps FontSubstitutes so Windows "
                "draws most shell UI in your chosen face. An original backup is saved first."
            ),
            wraplength=760,
            justify="left",
            text_color=MUTED,
            anchor="w",
        ).grid(row=1, column=0, sticky="w", padx=24, pady=(0, 16))

        current = fs.get_system_ui_substitute()
        self.sys_status = ctk.CTkLabel(
            card,
            text=f"Active: {current}" if current else "Active: Segoe UI (default)",
            font=ctk.CTkFont(size=13, weight="bold"),
            text_color=ACCENT,
            anchor="w",
        )
        self.sys_status.grid(row=2, column=0, sticky="w", padx=24, pady=(0, 14))

        row = ctk.CTkFrame(card, fg_color="transparent")
        row.grid(row=3, column=0, sticky="ew", padx=24, pady=(0, 24))
        row.grid_columnconfigure(0, weight=1)

        self.sys_font = FontCombo(row, self.fonts, width=300)
        self.sys_font.grid(row=0, column=0, sticky="w")
        if current and current in self.fonts:
            self.sys_font.set(current)
        elif "Segoe UI" in self.fonts:
            self.sys_font.set("Segoe UI")
        elif self.fonts:
            self.sys_font.set(self.fonts[0])

        primary_btn(row, "Apply substitute", self._apply_system, width=150).grid(row=0, column=1, padx=10)
        ghost_btn(row, "Restore Segoe UI", self._restore_system, width=150).grid(row=0, column=2)

        tip = ctk.CTkFrame(body, fg_color=SOFT, corner_radius=10)
        tip.grid(row=1, column=0, sticky="ew", pady=(16, 0))
        ctk.CTkLabel(
            tip,
            text=(
                "Prefer complete UI fonts. Decorative or symbol fonts can make Windows hard to read. "
                "Modern WinUI apps often ignore this substitute."
            ),
            wraplength=760,
            justify="left",
            text_color=MUTED,
            anchor="w",
        ).grid(row=0, column=0, padx=20, pady=16, sticky="w")

        ghost_btn(body, "Restart Explorer", self._restart_explorer, width=170).grid(
            row=2, column=0, sticky="w", pady=(16, 0)
        )

    # ── Backup ─────────────────────────────────────────────────────────

    def _build_backup_page(self, parent: ctk.CTkFrame) -> None:
        self._page_header(
            parent,
            "Backup",
            "Keep a baseline of your fonts and optional named snapshots.",
        )

        body = ctk.CTkFrame(parent, fg_color="transparent")
        body.grid(row=1, column=0, sticky="nsew", padx=36, pady=(12, 28))
        body.grid_columnconfigure(0, weight=1)
        body.grid_columnconfigure(1, weight=1)

        original = ctk.CTkFrame(body, fg_color=SIDEBAR, corner_radius=10)
        original.grid(row=0, column=0, sticky="nsew", padx=(0, 10))
        original.grid_columnconfigure(0, weight=1)

        ctk.CTkLabel(
            original,
            text="Original baseline",
            font=ctk.CTkFont(size=18, weight="bold"),
            anchor="w",
        ).grid(row=0, column=0, sticky="w", padx=24, pady=(24, 8))

        self.backup_status = ctk.CTkLabel(
            original, text="", justify="left", text_color=MUTED, anchor="w", wraplength=360,
        )
        self.backup_status.grid(row=1, column=0, sticky="w", padx=24, pady=(0, 16))

        actions = ctk.CTkFrame(original, fg_color="transparent")
        actions.grid(row=2, column=0, sticky="ew", padx=24, pady=(0, 24))
        primary_btn(actions, "Save original", self._save_original, width=140).pack(side="left", padx=(0, 8))
        ghost_btn(actions, "Restore", self._restore_original, width=100).pack(side="left", padx=(0, 8))
        ghost_btn(actions, "Open folder", self._open_backup_folder, width=120).pack(side="left")

        snap = ctk.CTkFrame(body, fg_color=SIDEBAR, corner_radius=10)
        snap.grid(row=0, column=1, sticky="nsew", padx=(10, 0))
        snap.grid_columnconfigure(0, weight=1)

        ctk.CTkLabel(
            snap,
            text="Named snapshots",
            font=ctk.CTkFont(size=18, weight="bold"),
            anchor="w",
        ).grid(row=0, column=0, sticky="w", padx=24, pady=(24, 6))

        ctk.CTkLabel(
            snap,
            text="Extra save points before trying a new look.",
            text_color=MUTED,
            anchor="w",
        ).grid(row=1, column=0, sticky="w", padx=24, pady=(0, 14))

        self.snapshot_label = ctk.CTkEntry(
            snap, height=36, corner_radius=6,
            placeholder_text="Label, e.g. before Consolas",
        )
        self.snapshot_label.grid(row=2, column=0, sticky="ew", padx=24, pady=(0, 10))

        primary_btn(snap, "Save snapshot", self._save_snapshot, width=140).grid(
            row=3, column=0, sticky="w", padx=24, pady=(0, 16)
        )

        self.snapshot_menu = ctk.CTkOptionMenu(
            snap, values=["(no snapshots yet)"], height=36, corner_radius=6,
        )
        self.snapshot_menu.grid(row=4, column=0, sticky="ew", padx=24, pady=(0, 10))

        ghost_btn(snap, "Restore snapshot", self._restore_snapshot, width=160).grid(
            row=5, column=0, sticky="w", padx=24, pady=(0, 24)
        )

        note = ctk.CTkFrame(body, fg_color=SOFT, corner_radius=10)
        note.grid(row=1, column=0, columnspan=2, sticky="ew", pady=(16, 0))
        ctk.CTkLabel(
            note,
            text=(
                "Stored in %LOCALAPPDATA%\\SysFont. "
                "Restoring system UI mappings needs Administrator rights and a sign-out."
            ),
            wraplength=900,
            justify="left",
            text_color=MUTED,
            anchor="w",
        ).grid(row=0, column=0, padx=20, pady=14, sticky="w")

    # ── logic (unchanged behavior) ─────────────────────────────────────

    def _refresh_backup_status(self) -> None:
        info = fs.get_original_backup_info()
        if info:
            created = info.get("created_at") or "unknown time"
            self.backup_status.configure(
                text=f"Saved {created}\n{info['path']}"
            )
        else:
            self.backup_status.configure(
                text="No baseline yet — created automatically on first change, or save now."
            )

        snaps = fs.list_snapshots()
        self._snapshot_paths = {s["name"]: s["path"] for s in snaps}
        if snaps:
            labels = [s["name"] for s in snaps]
            self.snapshot_menu.configure(values=labels)
            self.snapshot_menu.set(labels[0])
        else:
            self.snapshot_menu.configure(values=["(no snapshots yet)"])
            self.snapshot_menu.set("(no snapshots yet)")

    def _load_current(self) -> None:
        try:
            elements = {e.key: e for e in fs.get_element_fonts()}
        except OSError as exc:
            messagebox.showerror("Read failed", str(exc))
            return

        for key, _ in ELEMENT_KEYS:
            el = elements.get(key)
            if not el:
                continue
            self.element_vars[key]["face"].set(el.face)
            size_entry = self.element_vars[key]["size"]
            size_entry.delete(0, "end")
            size_entry.insert(0, str(int(round(el.size_pt))))

        if elements:
            first = elements[ELEMENT_KEYS[0][0]]
            self.all_font.set(first.face)
            self.all_size.delete(0, "end")
            self.all_size.insert(0, str(int(round(first.size_pt))))

        current = fs.get_system_ui_substitute()
        if hasattr(self, "sys_status"):
            self.sys_status.configure(
                text=f"Active: {current}" if current else "Active: Segoe UI (default)"
            )
        self._update_preview()

    def _parse_size(self, raw: str, *, fallback: float = 9.0) -> float:
        try:
            value = float(str(raw).strip())
        except (TypeError, ValueError):
            return fallback
        return max(1.0, min(72.0, value))

    def _on_element_change(self, key: str) -> None:
        label = dict(ELEMENT_KEYS).get(key)
        if label and self.preview_target.get() == label:
            self._update_preview()

    def _update_preview(self, *_args) -> None:
        label = self.preview_target.get()
        key = next((k for k, l in ELEMENT_KEYS if l == label), "menu")
        face = self.element_vars[key]["face"].get()
        size = self._parse_size(self.element_vars[key]["size"].get())
        self.preview.configure(state="normal")
        self.preview.configure(font=ctk.CTkFont(family=face, size=max(14, int(size + 8))))
        self.preview.configure(state="disabled")

    def _collect_updates(self) -> dict[str, tuple[str, float]]:
        return {
            key: (vars_["face"].get(), self._parse_size(vars_["size"].get()))
            for key, vars_ in self.element_vars.items()
        }

    def _apply_elements(self) -> None:
        try:
            fs.apply_element_fonts(self._collect_updates())
            self._refresh_backup_status()
        except OSError as exc:
            messagebox.showerror("Apply failed", str(exc))
            return
        messagebox.showinfo("Applied", "Element fonts were updated.")

    def _apply_all_elements(self) -> None:
        face = self.all_font.get()
        size = self._parse_size(self.all_size.get())
        for key, _ in ELEMENT_KEYS:
            self.element_vars[key]["face"].set(face)
            entry = self.element_vars[key]["size"]
            entry.delete(0, "end")
            entry.insert(0, str(int(round(size))))
        self._update_preview()
        try:
            fs.apply_all_elements(face, size)
            self._refresh_backup_status()
        except OSError as exc:
            messagebox.showerror("Apply failed", str(exc))
            return
        messagebox.showinfo("Applied", f"All elements set to {face} ({size:.0f} pt).")

    def _apply_system(self) -> None:
        if not fs.is_admin():
            if messagebox.askyesno(
                "Admin required",
                "Changing the system UI font needs Administrator rights.\n\nRelaunch elevated now?",
            ):
                self._elevate()
            return

        face = self.sys_font.get().strip()
        if not face:
            messagebox.showwarning("No font", "Choose a font family first.")
            return
        if face.casefold() == "segoe ui":
            messagebox.showinfo("Already default", "Use Restore Segoe UI to undo a substitution.")
            return

        if not messagebox.askyesno(
            "Confirm",
            f"Replace Segoe UI with “{face}”?\n\n"
            "Your original fonts backup will be kept.\n"
            "You will need to sign out for the change to fully apply.",
        ):
            return

        try:
            fs.apply_system_ui_font(face)
            self._refresh_backup_status()
        except Exception as exc:
            messagebox.showerror("Apply failed", str(exc))
            return

        self.sys_status.configure(text=f"Active: {face}")
        messagebox.showinfo(
            "Saved",
            "System UI font mapping updated.\nSign out (or restart) for it to take effect.",
        )

    def _restore_system(self) -> None:
        if not fs.is_admin():
            if messagebox.askyesno(
                "Admin required",
                "Restoring Segoe UI needs Administrator rights.\n\nRelaunch elevated now?",
            ):
                self._elevate()
            return

        if not messagebox.askyesno("Confirm", "Restore the default Segoe UI system font mapping?"):
            return

        try:
            fs.restore_system_ui_font()
        except Exception as exc:
            messagebox.showerror("Restore failed", str(exc))
            return

        self.sys_status.configure(text="Active: Segoe UI (default)")
        messagebox.showinfo("Restored", "Segoe UI restored. Sign out for the change to take effect.")

    def _save_original(self) -> None:
        exists = fs.original_backup_exists()
        if exists and not messagebox.askyesno(
            "Overwrite original?",
            "An original backup already exists.\n\n"
            "Overwrite it with the fonts currently in use?\n"
            "(Only do this if the current fonts are the ones you want as your baseline.)",
        ):
            return
        try:
            path = fs.save_original_backup(overwrite=True)
        except Exception as exc:
            messagebox.showerror("Backup failed", str(exc))
            return
        self._refresh_backup_status()
        messagebox.showinfo("Backup saved", f"Original fonts saved to:\n{path}")

    def _restore_original(self) -> None:
        include_system = True
        if include_system and not fs.is_admin():
            if messagebox.askyesno(
                "Admin recommended",
                "Restoring the full original backup (including system UI) needs Administrator rights.\n\n"
                "Relaunch elevated now?\n\n"
                "Choose No to restore only title bars / menus / icons (no Segoe substitute).",
            ):
                self._elevate()
                return
            include_system = False

        if not messagebox.askyesno(
            "Restore original fonts",
            "Restore element fonts"
            + (" and system UI mapping" if include_system else "")
            + " from the original backup?",
        ):
            return

        try:
            result = fs.restore_original_fonts(include_system_ui=include_system)
        except PermissionError as exc:
            messagebox.showerror("Admin required", str(exc))
            return
        except Exception as exc:
            messagebox.showerror("Restore failed", str(exc))
            return

        self._load_current()
        msg = []
        if result.get("elements_restored"):
            msg.append("Element fonts restored.")
        if result.get("system_ui_restored"):
            msg.append("System UI mapping restored.")
        if result.get("sign_out_needed"):
            msg.append("Sign out for the system UI change to take full effect.")
        messagebox.showinfo("Restored", "\n".join(msg) or "Nothing to restore.")

    def _save_snapshot(self) -> None:
        label = self.snapshot_label.get().strip() or None
        try:
            path = fs.save_named_snapshot(label)
        except Exception as exc:
            messagebox.showerror("Snapshot failed", str(exc))
            return
        self.snapshot_label.delete(0, "end")
        self._refresh_backup_status()
        messagebox.showinfo("Snapshot saved", f"Saved:\n{path}")

    def _restore_snapshot(self) -> None:
        name = self.snapshot_menu.get()
        path = self._snapshot_paths.get(name)
        if not path:
            messagebox.showinfo("No snapshot", "Save a snapshot first.")
            return

        include_system = fs.is_admin()
        if not include_system and messagebox.askyesno(
            "Admin recommended",
            "This snapshot may include a system UI mapping.\n\n"
            "Relaunch elevated to restore everything?\n\n"
            "Choose No to restore only element fonts.",
        ):
            self._elevate()
            return

        if not messagebox.askyesno("Restore snapshot", f"Restore fonts from:\n{name}?"):
            return

        try:
            result = fs.restore_from_backup(Path(path), include_system_ui=include_system)
        except Exception as exc:
            messagebox.showerror("Restore failed", str(exc))
            return

        self._load_current()
        msg = []
        if result.get("elements_restored"):
            msg.append("Element fonts restored.")
        if result.get("system_ui_restored"):
            msg.append("System UI mapping restored.")
        if result.get("sign_out_needed"):
            msg.append("Sign out for the system UI change to take full effect.")
        messagebox.showinfo("Restored", "\n".join(msg) or "Nothing to restore.")

    def _open_backup_folder(self) -> None:
        try:
            fs.open_backup_folder()
        except Exception as exc:
            messagebox.showerror("Open failed", str(exc))

    def _restart_explorer(self) -> None:
        if not messagebox.askyesno(
            "Restart Explorer",
            "Explorer will close and reopen. Unsaved Explorer windows may be lost. Continue?",
        ):
            return
        try:
            fs.restart_explorer()
        except Exception as exc:
            messagebox.showerror("Restart failed", str(exc))

    def _elevate(self) -> None:
        try:
            fs.relaunch_as_admin()
        except OSError as exc:
            messagebox.showerror("Elevation failed", str(exc))
            return
        self.destroy()

    def _set_appearance(self, mode: str) -> None:
        ctk.set_appearance_mode("Light" if mode == "☀" else "Dark")


def main() -> None:
    app = FontApp()
    app.mainloop()


if __name__ == "__main__":
    main()
