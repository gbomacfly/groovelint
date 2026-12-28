# Accessibility

**English** · [Deutsch](ACCESSIBILITY.de.md)

groovelint should be usable by everybody, whatever they see with or type on. The goal is
[WCAG 2.2](https://www.w3.org/TR/WCAG22/), level AA. Nobody has certified that.

## What works

- **Keyboard:** everything can be reached and used without a mouse. The file browser has [keys of its own](docs/GUIDE.md#file-browser),
  `/` leads to the search. Esc closes explanations and menus.
- **Screen readers:** headings, areas, labels of fields and buttons, and messages are marked as such. In the file browser, the arrow
  keys go through the files, and the page tells which one it is and whether it is selected.
- **Seeing:** light and dark, a theme with high contrast and your own colours are under *Settings → Appearance*. Zooming in up
  to 400 % moves the content below each other.
- **Without JavaScript**, all pages work apart from conveniences such as the player.
- **Languages:** the page tells its language, so that screen readers pronounce it right.

## How it is tested

Before larger releases, all pages are checked by a program (axe-core) in several widths, without open findings in the last
run. That finds missing labels and low contrast, but not everything. **Nobody who relies on a screen reader has tested it yet.** If you
do, your experience is worth a lot.

## Known limits

- Long tables, such as in the file browser, scroll sideways on narrow screens.
- Pictures from the internet and embedded covers have no description of what they show.
- The guide has pictures of the web UI with short descriptions only.

## Tell us

If something keeps you from using groovelint, please [open an issue](https://github.com/gbomacfly/groovelint/issues/new/choose). Say
which page it is and what you use, for example "NVDA with Firefox". Such problems come before new features.
