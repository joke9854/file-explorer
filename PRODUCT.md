# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

<!-- A native Windows 11 desktop program, drawn by itself with Direct2D and DirectWrite. The schema has no value for Windows; none of the phone rules apply. -->

## Users

One person first: reads code but does not write it, uses Windows 11 in Italian on a laptop with 8 GB of memory (screen at 125 %) and a 24-inch monitor
beside it, mostly in the evening or in a dim room. Browses folders of screenshots, screen recordings, series, photos and PDFs by mouse wheel and touchpad.
Later perhaps others who want File Pilot's speed with full file names.

## Product Purpose

A file explorer that replaces Windows' own one: as light and quick as File Pilot, and it shows whole file names over several lines. It succeeds when the
person can use it all day instead of any other explorer.

## Positioning

File names are never cut to a stub in the grid, on a program that needs about 15 MB of memory and starts in about 0.15 seconds.

## Operating Context

Two windows side by side or one window with two panes, often on two screens with different scaling. File Explorer and other programs stay in use beside it,
so the clipboard, dragging, the Recycle Bin, right-click entries and keys are those of Windows.

## Capabilities and Constraints

- Done (0.6.0): grid with names on up to three lines, list with columns, tabs, two panes, Home with favourites, sidebar with drives, search, thumbnails,
  preview of pictures, text, PDF, video and sound.
- Being built (milestone 7): selecting several items, copy, move, rename, delete, new folder, undo, dragging, the right-click menu.
- Planned (milestone 8): settings, themes, sizes of icons and text, distance of the wheel, recent files as an option, the language of Windows, an installer.
- Decided for the design: a toolbar that is always visible; dark and light, dark leading.
- To be designed now and built later: command search, renaming many files, folder sizes, colour tags.
- Everything must be drawable with Direct2D: flat fills, rounded rectangles, lines, simple shadows, text. No blur behind the window or costly effects,
  since memory and speed come first. Fonts must be part of Windows 11.
- Icons of files and folders come from Windows. Texts must have room for Italian, which is longer than English.
- Undecided: the name of the program. "File explorer" is a working title.

## Brand Commitments

- Looks like Windows 11, played straight (chosen by the person out of three looks on 2026-12-23): Windows' greys, Windows' accent colour, Segoe UI,
  Fluent's line icons. Its neighbours are Windows Explorer, Files, File Pilot and Filesmash, and their finish is the level to reach.

## Evidence on Hand

Pictures and measurements of each build on GitHub, and what the person found in each version (PLAN.md).

## Product Principles

1. The files come first, and their names are whole.
2. Speed and low memory win over decoration.
3. What someone knows from Windows works here without learning it.
4. Nothing happens to files without it being clear beforehand what will happen.

## Accessibility & Inclusion

Everything works by keyboard. Text keeps a contrast of at least 4.5 to 1. Colour is never the only sign: tags have names.
