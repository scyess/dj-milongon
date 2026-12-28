## Milonga Pane

- Add ability to collapse tandas into just the top bar.
- Move the "Columns" select button into a right click menu when the user selects the columns. The user would still be able to make multiple selections before the menu closes. Ideally the columns could change dynamically with the users' selections, but if that requires fragile code, a lot of work, or a new library, we can skip this requirement.
- Add two new ways to add a tanda to the library
  - Create a right-click menu on the tanda with an "Add New to Library" option. There should also be an "Update in Library" option if the tanda is already saved to the library.
  - Allow the user to drag the tanda to the tanda pane in the library. If the tanda is already in the library, the user should get an ("Add New Tanda" | "Update Existing Tanda") option.
  - After these are done, remind me to evaluate whether we need to keep the "add to library" button at all.

## Equalizer

- The values -15 to +15 need to be clearly labed as dB
- The EQ should have a better way to visualize when clipping is about to happen. Let's evaluate options. All these options would show visual indicators whether the EQ is enabled or not. They would work for each frequency slider as well as the preamp.
  - The EQ has a running waveform of the selected track. A color change can show progress as the track plays, but the track should not be controllable from the EQ. This waveform has a dotted red line at the top showing when clipping will happen. As the user adjusts the EQ values, the waveform shrinks and rises accordingly. If any part of the waveform gets above the line (where clipping will occur), the background of the waveform turns read.
  - Without the waveform, show the value on each EQ bar above which clipping will occur. This can move dynamically with the track that's playing and when the user adjusts values in the EQ itself.
  - I am also open to other options if you have more suggestions.
- Add a small horizontal slider to add reverb. (Defaults to 0, or far left)

## Details

### Milonga

- Add a setting for preset cortina times. After that number of seconds, the cortina will automatically fade. This can be turned off, and is turned off for new milongas or milongas opened without any value. The user can add a default value number of seconds in Settings, but it is still automatically off unless turned on for any given milonga.
- Add a toggle to show the "Next Tanda" from the display. It is enabled by default and for any older milongas that don't have a value for it.
- Let's valuate options to add an option to use a video for a display background instead of only a static image.

## Library

- **Bug:** The bar on the left that indicates that a track is already in use in the open milonga does not seem to work on Windows.
- Change the column selection as described in the Milonga Pane section above.
- New column: BpM (Beats per Minute). The column is available for selection but not in the list of default columns.
- Color code tracks by genre. The user can choose in Settings the font colors he would like to see the track information in the library by genre. For example, the user might choose to see Cortinas in yellow, Valzes in green, etc. By default, the color will be the current default (black in light mode, white in dark mode). Open question: will the user need to define colors for both light and dark mode, or will you be able to adjust those dynamically so a yellow in dark mode also looks like a legible yellow in light mode?)
- The user can double-click a value in a column in the library, and can update the tag on the file from there. They would still have to confirm the standard confirmation box.
- It's finally time to allow the user to move a track to the library with ⌘↵. We will not want an "Add to milonga" (that will take up too much space), but we can have some sort of ➡ or ➡️ that is always on the right side of the track that will do it. (Not in the column, but always visible to the right of the column, and deemphaized though still functional if the track is already in the milonga. These will move the track into the currently selected tanda. If no tanda is selected, it will Give the user a selection box with the names of all the current tandas in order and a "New Tanda" option at the bottom.
- Let's create a new selection view so that the user can navigate the file system inside the library. (Perhaps a new tab? Let's discuss.) The goal is that the user would like to see track metadata and even hear a preview before deciding to add it to the library.
- The new view could also support a search similar to the library search, but looking at meta tags for files that are on the file system and not yet imported. (For example, looking for tracks with D'Arienzo as the Orchestra (Artist).)
- Discuss: what would it take to be able to handle 60,000 tracks in the library at once?
- When a huge number of files is being imported, there needs to be some indicator that the system is still working. Maybe a progress bar
- When a track import into the library is taking a long time, there should be a way to cancel.

## Application Menu

- Add another export value allowing the user to create a copy of the entire milonga that he can play on any device that has DJ Milongón. This would create a `.zip` that includes
  - A copy of all the music files the milonga references
  - A copy of all background images the milonga uses
  - A copy of any other external files the milonga points to and can use
  - A version of the .milonga file with relative paths to all the resources that have been copied into the archive. The idea is that the user can unzip the file on a brand new, empty device, load the `.milonga` file, and everything will play.

## Miscellaneous

- Let's discuss options to compare an open milonga with another `.milonga` file to see what tracks are in both. (The idea is the DJ would like to see what tracks he has played already in a previous milonga.)
- Let's discuss the viability of adding Sound API, Sample Rate, and Audio Buffer that Mixxx supports
  ![Mixxx screenshot](./images/mixxx%20advanced%20options.jpg)
