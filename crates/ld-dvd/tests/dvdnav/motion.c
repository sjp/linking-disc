/*
 * Plays a disc's motion menus with libdvdnav from first play, pressing remote keys at
 * chosen NAV packs, and prints what the player does.
 *
 *     motion <disc> <output> [<nav> <key>]...
 *
 * <disc> is a VIDEO_TS directory's parent. When the player has read NAV pack <nav>
 * (counted from 1 from first play), <key> is pressed: Up, Down, Left, Right or Enter.
 * The program writes to <output>:
 *
 *     cell <titleset> <pgc> <cell>              a cell starts
 *     nav <n> pgc <pgc> buttons <b> button <s> ptm <start> <end>
 *                                               NAV pack n: its buttons, the selected
 *                                               one, its VOBU's start and end time
 *     press <key>                               a key is pressed
 *     packs <video> <audio> <subpicture>        the packs of each stream in the cell
 *     still <pgc> <seconds>                     a still (255: until a button is pressed)
 *
 * A still of a limited time is skipped, so the program chain goes on; the program ends
 * at the first still without a limit. Anything else (the player stopping, an error) is
 * written as `error: ...` and ends the program with status 1.
 */

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <dvdnav/dvdnav.h>

static FILE *out;

static void fail(const char *what, dvdnav_t *nav) {
  fprintf(out, "error: %s%s%s\n", what, nav ? ": " : "", nav ? dvdnav_err_to_string(nav) : "");
  exit(1);
}

static int current_pgc(dvdnav_t *nav) {
  int32_t title, pgcn, pgn;
  if (dvdnav_current_title_program(nav, &title, &pgcn, &pgn) != DVDNAV_STATUS_OK) fail("no program chain", nav);
  return pgcn;
}

static void press(dvdnav_t *nav, const char *key) {
  pci_t *pci = dvdnav_get_current_nav_pci(nav);
  fprintf(out, "press %s\n", key);
  dvdnav_status_t status;
  if (!strcmp(key, "Up")) status = dvdnav_upper_button_select(nav, pci);
  else if (!strcmp(key, "Down")) status = dvdnav_lower_button_select(nav, pci);
  else if (!strcmp(key, "Left")) status = dvdnav_left_button_select(nav, pci);
  else if (!strcmp(key, "Right")) status = dvdnav_right_button_select(nav, pci);
  else if (!strcmp(key, "Enter")) status = dvdnav_button_activate(nav, pci);
  else fail("unknown key", NULL);
  if (status != DVDNAV_STATUS_OK) fail("the key did nothing", nav);
}

int main(int argc, char **argv) {
  if (argc < 3 || argc % 2 == 0) {
    fprintf(stderr, "usage: motion <disc> <output> [<nav> <key>]...\n");
    return 2;
  }
  if (!(out = fopen(argv[2], "w"))) {
    fprintf(stderr, "cannot write %s\n", argv[2]);
    return 2;
  }
  dvdnav_t *nav;
  if (dvdnav_open(&nav, argv[1]) != DVDNAV_STATUS_OK) fail("cannot open the disc", NULL);
  dvdnav_set_readahead_flag(nav, 0);
  dvdnav_menu_language_select(nav, "en");
  int titleset = 0, navs = 0, next_press = 3, counts[3] = {0, 0, 0}, in_cell = 0;
  uint8_t block[DVD_VIDEO_LB_LEN];
  for (int i = 0; i < 1000000; i++) {
    int32_t event, len;
    if (dvdnav_get_next_block(nav, block, &event, &len) != DVDNAV_STATUS_OK) fail("cannot play", nav);
    switch (event) {
    case DVDNAV_BLOCK_OK:
      if (block[14] == 0 && block[15] == 0 && block[16] == 1) {
        if (block[17] == 0xe0) counts[0]++;
        else if (block[17] == 0xbd) {
          uint8_t sub = block[14 + 9 + block[14 + 8]];
          if (sub == 0x80) counts[1]++;
          else if ((sub & 0xe0) == 0x20) counts[2]++;
        }
      }
      break;
    case DVDNAV_VTS_CHANGE:
      titleset = ((dvdnav_vts_change_event_t *)block)->new_vtsN;
      break;
    case DVDNAV_CELL_CHANGE:
      if (in_cell) fprintf(out, "packs %d %d %d\n", counts[0], counts[1], counts[2]);
      counts[0] = counts[1] = counts[2] = 0;
      in_cell = 1;
      fprintf(out, "cell %d %d %d\n", titleset, current_pgc(nav),
              ((dvdnav_cell_change_event_t *)block)->cellN);
      break;
    case DVDNAV_NAV_PACKET: {
      pci_t *pci = dvdnav_get_current_nav_pci(nav);
      int32_t selected = 0;
      dvdnav_get_current_highlight(nav, &selected);
      navs++;
      fprintf(out, "nav %d pgc %d buttons %d button %d ptm %u %u\n", navs, current_pgc(nav),
              pci->hli.hl_gi.btn_ns, selected, pci->pci_gi.vobu_s_ptm, pci->pci_gi.vobu_e_ptm);
      while (next_press + 1 < argc && atoi(argv[next_press]) == navs) {
        press(nav, argv[next_press + 1]);
        next_press += 2;
      }
      break;
    }
    case DVDNAV_STILL_FRAME: {
      int length = ((dvdnav_still_event_t *)block)->length;
      fprintf(out, "packs %d %d %d\n", counts[0], counts[1], counts[2]);
      counts[0] = counts[1] = counts[2] = 0;
      in_cell = 0;
      fprintf(out, "still %d %d\n", current_pgc(nav), length);
      if (length == 0xff) {
        dvdnav_close(nav);
        return fclose(out) == 0 ? 0 : 1;
      }
      dvdnav_still_skip(nav);
      break;
    }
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
  return 1;
}
