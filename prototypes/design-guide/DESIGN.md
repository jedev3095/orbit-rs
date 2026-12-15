# Orbit prototype brief

Source: `ui-design.md` from Downloads, read on 31 October 2026.

Audience: frequent Windows desktop users managing several Roblox accounts. Mouse and keyboard, repeated tasks, often a short window between launches.

Primary task: find accounts, select them, choose an experience, then launch. The selected account count and destination must be visible together.

Tone: precise, calm, practical. Never promotional.

Density: a compact desktop workbench with a real table, clear labels and visible controls. Body text is 16px; secondary and table text is 14px. Controls have at least 32px targets, with a 44px primary launch action.

Reference feel: retain Orbit's restored launch sidebar. Borrow VS Code's economical navigation, Steam's persistent destination/action relationship and Bitwarden's readable account lists. No product artwork or copied components.

One memorable choice: a selection summary directly above Launch describes the accounts and destination as one command. The rest of the screen stays quiet.

Constraints: a separate HTML/CSS/JavaScript prototype. No changes to the Rust app or its vault. No network requests, real accounts, passwords, authentication or Roblox launches. Sample data must be labelled. Flat blue/violet theme accents, sentence case, no decorative dot separators, no gradients or shine. Windows Segoe UI is chosen for familiar small-text rendering and local availability, rather than a downloaded font.

## Decisions

- Four destinations with meaningful local content: Accounts, Places, Activity, Settings.
- Launch settings remain visible beside the table on wide screens and precede it on narrow screens.
- One solid primary action: Launch. Add/import/export remain secondary account tools.
- Unknown balances say Unknown; zero is kept distinct. No automatic Default group.
- Filters, sorting and pagination live in the URL. Selection and launch drafts survive ordinary rendering and navigation.
- Pagination at 25 rows keeps large sets manageable. Only the table scrolls horizontally at narrow widths.
- Native dialogs, labelled inputs, persistent field errors, visible focus, a skip link and reduced-motion support.
- No claim of a live vault, connected API or successful real sign-in. Simulated actions are explicitly named.

## Prototype scope

Selection, search, grouping, pagination, sample add/edit/import/export, reversible removal, experience selection, launch validation, a simulated launch queue, activity history, theme and density preferences. Preview scenarios cover empty, loading, offline, expired and large account sets.

The sample account store is kept only in browser memory. URL parameters preserve the current view; no real Orbit files are read. Settings use this prototype's own localStorage key.

## Subtraction pass

Segoe UI is retained for this Windows tool's task density and language coverage. The flat accent is reserved for Launch and the current navigation state. Session colours carry literal labels. There are no gradients, glows, promotional cards, decorative dot separators, fabricated customer claims or page-load animation. Borders identify form controls and row boundaries rather than enclosing every region. The deliberately held loading scenario is labelled as a preview, rather than pretending to be network progress.
