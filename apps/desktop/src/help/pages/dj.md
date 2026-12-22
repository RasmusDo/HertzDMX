# Follow a DJ

The main tempo can follow players with PRO DJ LINK, such as CDJs and the XDJ-AZ. It never controls them.

> This was built from the messages of an XDJ-AZ that plays from USB, but Hertz itself has not been tried with a real player yet.
> Try it well before a show.

1. Connect the player and the computer to the same router with network cables. If the player shows an address that starts with
   169.254, restart it with its cable plugged in.
2. On an XDJ-AZ, turn on PRO DJ LINK mode in the UTILITY screen. This turns off decks 3 and 4.
3. Close rekordbox on the computer, because it uses the same network ports.
4. Open [DJ sync](dialog:dj) next to the tempo, and tick **Follow the DJ**.

Hertz follows the master deck, or the one you choose under **Deck to follow**. When the music stops, the last tempo goes on. Tracks
need a beat grid from rekordbox.

If the lights come before the sound, raise **Light delay in milliseconds**. To run the lights at half or double the tempo of the DJ,
use **÷2** and **×2** in [Masters](panel:masters).

The panel [DJ decks](panel:decks) shows the title, the waveform and the phrases of each track. Phrases need the phrase analysis of
rekordbox.
