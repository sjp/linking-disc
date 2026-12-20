/*
 * Replays sequences of remote key presses on a DVD-Video disc with libdvdnav, and
 * prints what the player shows after each press.
 *
 *     replay <disc> <script> <output>
 *
 * <disc> is a disc image or a VIDEO_TS directory's parent. Each line of <script> is one
 * sequence: key names (Up, Down, Left, Right, Enter, Title, Menu, Return) separated by
 * spaces, pressed one after another from first play; a sequence may be empty. The
 * player is opened afresh for each sequence.
 *
 * For each sequence it writes to <output> `= <sequence>`, then one line for the menu first
 * play leads to and one for each press:
 *
 *     <key>: titleset <t> menu <m> button <b> of <n>
 *
 * where <m> is the program chain of the titleset's menu domain showing the still and
 * <b> the selected button. A menu whose movie loops never shows a still: once one of its
 * cells plays a second time it is taken as shown, and ` looping` ends the line. The line
 * is followed by one line per button of the NAV pack's highlight
 * information: its rectangle, its neighbours, and the colours and contrasts of its
 * highlight and select states, each colour resolved through the program chain's
 * palette (so that two discs whose palettes order the colours differently print the
 * same). A key that does nothing leaves the still as it is. Anything else (a still
 * outside a titleset's menus, the player stopping, an error) is written as
 * `error: ...` and ends the program with status 1. The libraries' own messages go to
 * standard output and standard error.
 */

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <dvdnav/dvdnav.h>
#include <dvdread/dvd_reader.h>
#include <dvdread/ifo_read.h>

static const char *disc;
static FILE *out;
static dvd_reader_t *reader;
static ifo_handle_t *titleset_ifo[100];
static int titleset;

static void fail(const char *what, dvdnav_t *nav) {
  fprintf(out, "error: %s%s%s\n", what, nav ? ": " : "", nav ? dvdnav_err_to_string(nav) : "");
  exit(1);
}

/* The palette of program chain `pgcn` of the menu domain of titleset `t`. */
static const uint32_t *palette(int t, int pgcn) {
  static uint32_t colours[16];
  if (!reader && !(reader = DVDOpen(disc))) fail("cannot open the disc with libdvdread", NULL);
  if (t < 1 || t > 99) fail("no titleset", NULL);
  if (!titleset_ifo[t] && !(titleset_ifo[t] = ifoOpen(reader, t))) fail("cannot read a titleset's IFO", NULL);
  pgci_ut_t *ut = titleset_ifo[t]->pgci_ut;
  if (!ut || ut->nr_of_lus < 1) fail("the titleset has no menus", NULL);
  pgcit_t *pgcit = ut->lu[0].pgcit;
  if (pgcn < 1 || pgcn > pgcit->nr_of_pgci_srp) fail("no such program chain", NULL);
  memcpy(colours, pgcit->pgci_srp[pgcn - 1].pgc->palette, sizeof colours);
  return colours;
}

/* Plays until the player shows a still, or a menu whose movie loops; returns its program
 * chain and sets `looping` for a loop. A loop is a cell of a titleset's menu played again
 * with no other program chain in between: a menu that links back to itself when its cells
 * end, with its buttons live all along. Cells played on the way (a chain of clips, a cue
 * before the menu it leads to) are not seen again before another chain starts, so they
 * are passed. The NAV pack of the cell played again is read before returning, so that its
 * buttons are the ones shown. */
static int looping;

static int run_to_still(dvdnav_t *nav) {
  uint8_t block[DVD_VIDEO_LB_LEN];
  /* The program chain whose cells are being played, and which of them have played. */
  int run_titleset = 0, run_pgcn = 0;
  unsigned char played[256] = {0};
  looping = 0;
  for (int i = 0; i < 100000; i++) {
    int32_t event, len;
    if (dvdnav_get_next_block(nav, block, &event, &len) != DVDNAV_STATUS_OK) fail("cannot play", nav);
    switch (event) {
    case DVDNAV_VTS_CHANGE:
      titleset = ((dvdnav_vts_change_event_t *)block)->new_vtsN;
      break;
    case DVDNAV_STILL_FRAME: {
      int32_t title, pgcn, pgn;
      if (!dvdnav_is_domain_vtsm(nav)) fail("a still outside a titleset's menus", NULL);
      if (dvdnav_current_title_program(nav, &title, &pgcn, &pgn) != DVDNAV_STATUS_OK) fail("no program chain", nav);
      looping = 0;
      return pgcn;
    }
    case DVDNAV_CELL_CHANGE: {
      int cell = ((dvdnav_cell_change_event_t *)block)->cellN;
      int32_t title, pgcn, pgn;
      /* Loops are looked for in a titleset's menus only, as stills are. */
      if (!dvdnav_is_domain_vtsm(nav) ||
          dvdnav_current_title_program(nav, &title, &pgcn, &pgn) != DVDNAV_STATUS_OK) {
        run_pgcn = 0;
        break;
      }
      if (cell < 1 || cell > 255) fail("no such cell", NULL);
      if (titleset != run_titleset || pgcn != run_pgcn) {
        run_titleset = titleset;
        run_pgcn = pgcn;
        memset(played, 0, sizeof played);
      }
      if (played[cell]) looping = pgcn;
      played[cell] = 1;
      break;
    }
    case DVDNAV_NAV_PACKET:
      if (looping) return looping;
      break;
    case DVDNAV_WAIT:
      dvdnav_wait_skip(nav);
      break;
    case DVDNAV_STOP:
      fail("the player stopped", NULL);
      break;
    default:
      break;
    }
  }
  fail("no still", NULL);
  return 0;
}

/* The colours and contrasts of a highlight's colour word, resolved. */
static void colours(const uint32_t *pal, uint32_t word, char *text, size_t size) {
  size_t at = 0;
  for (int i = 3; i >= 0 && at < size; i--) {
    unsigned colour = (word >> (16 + 4 * i)) & 15, contrast = (word >> (4 * i)) & 15;
    at += snprintf(text + at, size - at, "%s%06x/%x", i == 3 ? "" : " ", pal[colour] & 0xffffff, contrast);
  }
}

static void show(dvdnav_t *nav, const char *key, int pgcn) {
  const uint32_t *pal = palette(titleset, pgcn);
  pci_t *pci = dvdnav_get_current_nav_pci(nav);
  int32_t selected = 0;
  dvdnav_get_current_highlight(nav, &selected);
  int buttons = pci->hli.hl_gi.btn_ns;
  fprintf(out, "%s: titleset %d menu %d button %d of %d%s\n", key, titleset, pgcn, selected, buttons,
          looping ? " looping" : "");
  for (int b = 1; b <= buttons; b++) {
    dvdnav_highlight_area_t highlight, select;
    if (dvdnav_get_highlight_area(pci, b, 0, &highlight) != DVDNAV_STATUS_OK ||
        dvdnav_get_highlight_area(pci, b, 1, &select) != DVDNAV_STATUS_OK)
      fail("no highlight area", nav);
    char h[80], s[80];
    colours(pal, highlight.palette, h, sizeof h);
    colours(pal, select.palette, s, sizeof s);
    btni_t *button = &pci->hli.btnit[b - 1];
    fprintf(out, "  %d: %u,%u-%u,%u up %d down %d left %d right %d highlight %s select %s\n", b,
           highlight.sx, highlight.sy, highlight.ex, highlight.ey, button->up, button->down,
           button->left, button->right, h, s);
  }
}

/* Presses `key`; returns whether the player moves on to another still. */
static int press(dvdnav_t *nav, const char *key) {
  pci_t *pci = dvdnav_get_current_nav_pci(nav);
  if (!strcmp(key, "Up")) dvdnav_upper_button_select(nav, pci);
  else if (!strcmp(key, "Down")) dvdnav_lower_button_select(nav, pci);
  else if (!strcmp(key, "Left")) dvdnav_left_button_select(nav, pci);
  else if (!strcmp(key, "Right")) dvdnav_right_button_select(nav, pci);
  else if (!strcmp(key, "Enter")) return dvdnav_button_activate(nav, pci) == DVDNAV_STATUS_OK;
  else if (!strcmp(key, "Title")) return dvdnav_menu_call(nav, DVD_MENU_Title) == DVDNAV_STATUS_OK;
  else if (!strcmp(key, "Menu")) return dvdnav_menu_call(nav, DVD_MENU_Root) == DVDNAV_STATUS_OK;
  else if (!strcmp(key, "Return")) return dvdnav_go_up(nav) == DVDNAV_STATUS_OK;
  else fail("unknown key", NULL);
  return 0;
}

int main(int argc, char **argv) {
  if (argc != 4) {
    fprintf(stderr, "usage: replay <disc> <script> <output>\n");
    return 2;
  }
  disc = argv[1];
  if (!(out = fopen(argv[3], "w"))) {
    fprintf(stderr, "cannot write %s\n", argv[3]);
    return 2;
  }
  FILE *script = fopen(argv[2], "r");
  if (!script) fail("cannot open the script", NULL);
  char line[65536];
  while (fgets(line, sizeof line, script)) {
    line[strcspn(line, "\r\n")] = 0;
    fprintf(out, "= %s\n", line);
    dvdnav_t *nav;
    if (dvdnav_open(&nav, disc) != DVDNAV_STATUS_OK) fail("cannot open the disc", NULL);
    dvdnav_set_readahead_flag(nav, 0);
    dvdnav_menu_language_select(nav, "en");
    titleset = 0;
    int pgcn = run_to_still(nav);
    show(nav, "start", pgcn);
    /* Not strtok: the libraries may use it themselves while playing. */
    for (char *key = line, *end; *key; key = end) {
      end = key + strcspn(key, " ");
      if (*end) *end++ = 0;
      if (!*key) continue;
      if (press(nav, key)) pgcn = run_to_still(nav);
      show(nav, key, pgcn);
    }
    dvdnav_close(nav);
  }
  fclose(script);
  return fclose(out) == 0 ? 0 : 1;
}
