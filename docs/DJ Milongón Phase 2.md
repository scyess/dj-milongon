## Bug Fixes and Missed Requirements (Priority 1\)

1. There seems to be a black dot after the headphone icon inside the tandas. (This only happens on Mac, not Windows.) What is that? Does it need to be deleted or is it an icon that is not reachable?  
   ![full screen](./images/bug1-1.png)  
   ![detail](./images/bug1-2.png)
2. Before any values (eg orchestra) in a tanda are specifically overridden by the user, the app tries to glean those values from the tracks in the tanda, which is great. However, when the milonga is explicitly saved by the user, it should also save all those tanda metadata values as if they were user overrides. This will keep the milongas consistent between when they’re saved and when they’re reloaded.  
3. When choosing a screen for the display window, the names of the screens for display do not match what I expect.  
   * Windows actual  
     `\\.\DISPLAY5 (2560x1440)`

     `\\.\DISPLAY1 (1536x864), this screen`
     
     `\\.\DISPLAY17 (1440x2560)`
   * Windows expected names  
     `Display 1: Internal Display`

     `Display 2: LG Ultra HD`

     `Display 3: DELL S2721QS`
   * Mac actual  
     `Montior #41055 (1728x1117)`

     `Montior #23304 (1920x1080)`

     `Montior #41366 (1440x2560)`
   * Mac expected names  
     `Built-in Display`

     `LG Ultra HD`

     `DELL S2721QS`

4. The **This milonga** pane is replaced when a tanda, track, or cortina is selected, which is good. However, there’s no way to get it back once it goes away. So instead of vanishing completely, it needs to have tabs at the top.  
   * If you select a Tanda, it should have a This Milonga tab and a tanda tab (which is open when you select the Tanda)  
   * If you select a Cortina, it should have a This Milonga tab and a cortina tab (which is open when you select the Cortina)  
   * If you select a track in a Tanda, it should have a This Milonga tab, a tanda tab for the Tanda, and a track tab (which is open when you select the Tanda) 

   In addition, the **DIsplay** options should only show up in the milonga tab.

   Let me know if you need clarification on anything here.

5. For milongas with more than three or four tandas, the overall DJ Milongón window starts to scroll. It can scroll down past the sound controls. But it shouldn’t be able to; there’s nothing below there. In the below screenshot, the rightmost scroll bar should not exist, and the play controls should always be at the bottom since there’s nothing below them (unless something appears below them like an error message; in that case, the error message is the new bottom.)

   ![screen pulled too far up](./images/bug5.png)

## Small Utility Changes (Priority 2\)

1. The **This milonga** pane now has **DIsplay** options for the display window. Let’s add that back to the Tanda and Cortina panes to define display settings that only work during that tanda or cortina. In addition, when in the **Tanda** or **Cortina** panes, there should be a checkbox (default to checked) called “Use Milonga Display”. When it’s checked, whatever is playing will use the settings defined in the milonga. When it’s unchecked, it will use the background image, background fading, background color, main text color, highlight color, font, etc. that the user defines for that cortina. The settings will be stored in the .metadata file for those objects in the same way as it is for the milonga.  
2. When the display window is open, the only way to get it off full-screen mode is to push Esc. Double-clicking anywhere in the window should also change it from full-screen to a regular window.  
3. Right now the application is in light/dark mode according to… I’m not sure. System settings? The clock? Add an option in Settings for the user to choose:  
   * Light mode  
   * Dark mode  
   * System default

   With “System default” being the default setting.

4. Right now, tracks in a tanda cannot be moved into a cortina slot, and vice versa. But we should allow dragging a track from a tanda into a corina slot, and dragging a track from a cortina slot into a tanda.  
5. Right now the main pane and the right pane are of a fixed size. I should be able to select the border between them and move it to change the relative size of one to the other (without changing the overall window size).  
6. When the cortina menu is open and there is a cortina folder selected, it shows songs from that folder. However, let’s make the height of that panel that displays those songs adjustable. It should have a minimum height of 300 pixels. The default height you already have is fine, but the user-selected height should persist in the application every time they see the list. (It’s not part of the milonga; its scope is the app.)  
7. The selection of cortinas from the cortina folder should allow sorting by song title or duration by clicking on the column header. Standard interface:  
   * Click a column that isn’t sorted by, and it sorts by that column ascending  
   * Click again, and it sorts by that column descending  
   * Click again, and it reverts to default sorting

   It can only sort by one column at a time.

8. Discard unsaved changes dialog opens when you take an action that will get rid of an active milonga that has unsaved changes. Currently this only gives you the option to cancel and discard.  
   ![existing chicken test](./images/utility-8.png)  
   * Change the title to “Close Milonga”  
   * Keep the text as it is.  
   * Give three options: “Cancel”, “Discard Changes,” “Save Milonga and Close”  
     * “Cancel” works as it does now.  
     * “Discard Changes” works as “Discard” does now  
     * “Save Milonga and Close” saves the milonga (as if the user had hit the “Save” button) and then takes whatever action the user requested before the chicken test.  
9. The user should be able to reorder the metadata columns around by dragging them to a new position. For now, let’s make moving them within one tanda also move them in all tandas. Later on we might add the feature to allow tandas to have separate columns and positions, so please code with that in mind. Moving the time header should not move the tanda total time.  
10. The user should be able to resize the metadata columns within the milonga. For now, let’s make resizing them within one tanda resize them for all tandas. Later on we might add the feature to allow tandas to have separate columns and column widths, so please code with that in mind.  
11. The user should be able to remove a tanda without selecting it. Right now “the user can select a tanda and click “Remove tanda”. But the tanda should have an X next to it (like a cortina) that removes the tanda. It works exactly like “Remove tanda” but can be clicked from the main pane instead of having to open the tanda in the right pane.  
12. The user should be able to rename tandas instead of just seeing “Tanda 1,” “Tanda 2,” etc. The names will be stored on the tanda metadata in the milonga. UX for editing is the same as editing a milonga name: Click on the tanda name to change it.  
13. Make the application easier to run. Right now it requires a bunch of local installations, and no one who has tried to run it locally except you has succeeded. Preferably, we will make running it locally simpler (keeping in mind that the goal is to generate .dmg and .exe files to locally install it and the possibility of a Linux install in the future). But even if it is not possible to make the run simpler, the documentation on how to run it and everything the local environment needs to be updated in the README.  
14. The **File** menu should also have an option to Open a milonga. It should also have an option to Open recent with a list of the last five .milonga files the user opened (in reverse chronological order)  
15. Currently, the only way to create a tanda is to drag files to the bottom of a milonga. We need a way to create a tanda between an existing cortina and an existing tanda (or between an existing tanga and a cortina). When creating a tanda that way, a cortina slot should also appear below it. Evaluate options for creating an empty tanda, dragging a track to where we want the new tanda, or both.

## Small New Features (Priority 3\)

1. Undo/Redo
2. The user needs the ability to highlight and move more than one track at a time by holding down “control” (Windows) or “command” (Mac) and selecting multiple tracks. Selecting a track, holding down “shift” and then selecting another track should highlight all tracks in between the first and the second, even between tandas, including cortinas.  
   * **Drag tracks:** Dragging when more than one track is selected should work just like dragging multiple tracks from a file browser: it moves them into the tanda the user drags them to (or to a new tanda if the user drags them there.)  
   * **Metadata Update**: When multiple tracks are selected, the user should be able to update the metadata in bulk for all tanda tracks selected. (Right now, the user can’t update Cortina data, but even if I decide later that they should be able to, this should only update tanda tracks.) The metadata should look like the normal menu when one track is selected, but with each field populated only if all of the values for every tanda track selected are the same. If the user writes changes back to the original file, the chicken test should make it explicit that they are updating multiple tracks.  
   * **Remove Tracks:** Highlighting multiple tracks and using the Delete key should remove the tracks from the milonga. If all tracks are removed from a tanda, that tanda is also removed.  
3. DJ Milongón should allow users to look up metadata for tracks. We will need a button the user can click when they have selected one or more tracks. It will ignore cortinas. When the user clicks the button, it will use MusicBrainz APIs to look up any metadata that DJ Milongón tracks. It then updates the fields on the tracks that are selected within the milonga as if the user had typed the change himself. Advise me if we need any additional licensing, keys, or information to connect to MusicBrainz.  
4. Repair missing files  
   * When an opened milonga has missing tracks or cortinas (some or all), a big green "Repair" button appears at the top, between the milonga's name and the New button. It asks for a root folder where the app can find tracks, then searches it and its subfolders for each missing file by file name. When several files share the name, it picks the one whose folders best match the missing path, counting matching folder names from the file upwards: for /files/songs/Tango.mp3, /randomdir/songs/Tango.mp3 beats /myfiles/Tango.mp3. The file name itself must be an exact match.  
   * It would build on what exists: missing files are detected when a milonga opens, flagged in the list, skipped in playback, and can't be written to.  
   * The button should exist for individual tracks, too, just after the red “MISSING” tag. That button will only attempt to repair the one track.

## New Feature: Playlist Library

We will need a way to manage a general playlist of songs. These aren’t part of a milonga, but are specific to the app. Songs can be added to the milonga from the Playlist Library just as they can from a file store. This will make it easier for a DJ to work from one window without having to drag from the system file selection.

* The list should be on the left side of the milonga and include two tabs: Tracks and Tandas. The list should be collapsible and expandable to make space for the milonga pane as the user wishes.
* The Library panel on the left can be popped out into a separate window. Tracks can still be dragged back and forth between the library window and the milonga in the main window. Closing the pop-out window replaces the library panel on the left of the main window.
* **Tracks Tab**  
  This tab is the list of individual tracks for easy reference by a user when building tandas or adding cortinas.  
  * Users can drag files to the Playlist Library the same way they can to the milonga window.  
  * Users can also choose to add entire directories or trees of directories to the list.  
  * The list will be long, so it will need a filter by metadata. There should be a way to search by year, genre, orchestra, singer. (Filtering by multiple criteria is an AND relationship)  
  * The automatic metadata lookup feature should also work in the playlist.  
  * Tracks should have the 🎧 icon which will start playing them in the preview sound channel.  
  * Any track that's in the open milonga will appear on the Tracks tab of the open milonga.
    * Any track dragged directly into the milonga also appears in the library.
    * If a user attempts to remove a track from the library that's in the open milonga, they get a chicken test warning them "Removing this track will remove it from the milonga. Proceed?"
* **Tandas Tab**  
  This tab contains sets of tracks previously organized into Tandas by the user.  
  * Tandas are displayed by Tanda name, orchestra, and genre.
    * They can also be expanded to see the names of the tracks in the tanda
  * Users can drag tandas from the Tandas tab into the milonga tab to add the tanda to the milonga. The user can place it after or before any tanda or cortina they like, but this always creates a new tanda. It will create slots for cortinas as necessary.
  * Users can also save tandas in their milongas to the Tandas library. They can do this in the Tanda tab with a button called "💾→📚" with tooltip text “Save to Library”. The user should get a pop-up confirming the tanda name, orchestra, and genre before saving.  
  * Tandas data is stored at the application level, but in a separate YML file with a .tandas extension. The tandas in the file should share the tanda contract with the milonga. When building this, make sure to extract and reuse as much code as possible following SOLID design principles.  
* Let’s add some new columns to the tandas and the library. These columns will not be visible by default in the tanda. We will need to give the user the ability to add/remove columns from tandas. The users’ column choices and options will be stored in the .milonga file at the milonga level (not per tanda). Below are the columns:  
  * **Comments:** This column will contain nothing but a 📄that the user can click on. When it opens, the user can see and edit comments about a track. The comments will be stored at the application level, not in a milonga, so all milongas that include that track will see the same comments.  
  * **Rating:** One to five stars, updatable by the user. Stored as a value between 1 and 5 in the same place as the Comments.  
  * **Bit Rate:** Display only value of kbps of the audio data of the track, pulled from the track itself (not stored)  
  * **Album**: Metadata pulled from the track about the album the track came from.  
  * **File Path and Name:** Read-only field of the location of the file. Probably will need to be initially sized smaller than the value for space reasons. Let’s default it to 250 pixel width.

## New Feature: Import/Export

To make DJ Milongón easy to use for people who already have playlists, and to make it easy to move playlists to other tools, we should support import and export of milongas. These options can be in the **File** menu.

* **Export:** Allow the export of milongas to the users’ choice of M3U and M3U8 format playlists. The export will ignore anything that the format doesn’t support (like milonga name, groupings of tandas, cortina art, ec) and simply create a playlist of files in the same order they are in the milonga. Any data that is an overlap between a DJ Milongón milonga and a M3U or M3U8 file should be included in the export.  
* **Import:** Importing a M3U or M3U8 file will create a new milonga in DJ Milongón. The app will have to infer what should be in a tanda and what should be in a cortina.  
  * The criterion for match will be orchestra. Please advise me on the prospect of a fuzzy match on orchestra name, or if we should do an exact match.  
  * A list of more than one individual track with the same orchestra will be considered a tanda, and should be grouped as such on import.  
  * The next track after this should be considered a cortina unless it has the same orchestra as the subsequent track, in which case the next group is also a tanda and the corina slot is blank.  
  * If there is ever a sequence of more than one track without the same orchestra, we will default those tracks into a tanda anyway. The last song in the sequence before the next sequence of matching orchestras will be considered the cortina.

## New Feature: Sound Visualization and Modulation

We will add an equalization to allow the user to control pitches at various frequencies, as well as store common configurations. The user will be able to store configurations so they can reuse them.

* An EQ icon will be displayed to the left of the volume slider on both the main and preview play bars.  
* When the user clicks the button, it will open an Equalizer window. The equalizer controls the sound for the associated output device. The windows should have the same controls, but it should be easy for the user to see whether they are looking at the main equalizer or the preview equalizer by the header of the window. The preview equalizer background should also be a slightly different color.  
  * The top of the window should have an “on/off” slider. When the slider is off, the equalizer settings don’t adjust the sound output. When it is on, obviously, they do.  
  * The Equalizer itself should be vertical sliders to adjust one range of pitches from \-15 dB at the bottom to \+15 dB at the top. The pitches are at 32Hz, 64Hz, 125Hz, 250Hz, 500Hz, 1KHz, 2KHz, 4KHz, 8KHz, and 16KHz  
  * There should also be a vertical Pre-amp slider that works as a standard pre-amp slider: it turns the overall volume up or down before the EQ. Also from \-15dB to 15dB.  
  * At the top of each of those sliders there should be a box where the user can type in the value they want directly. When they move the slider, it also updates the number. If they update the number to a valid value and hit enter or focus away, it moves the slider. If the number the user entered is not valid (outside the range of \-15 to 15), it reverts to the old value and the slider doesn’t move.  
  * There should be a horizontal Balance slider that adjusts the sound toward the left or right channel.  
  * There should be a “Reset” button that resets all the slider values to 0\.  
  * There should be a list of preset configurations for the values of the equalizer. These configurations are saved with the app, not with a milonga. Initially the list contains only “manual” and all settings are in their middle value. Next to the list will be a “Save Preset” button. When the user clicks it, they will get the option to the settings as a MediaMonkey .sde file in a known equalizer directory the app sets up. Later, choosing the preset in the list adjusts the configuration to the values in the preset. The user will use the file system’s defaults for things like loading and overwriting files. The display name in the app will be the file name less the .sde extension.  
  * The Equalizer window should also include a Mono toggle that mixes left and right into one channel when enabled. It is disabled by default.  
* The preview equalizer should also have a button “Use settings on Main” which will adjust the Main equalizer to have the same settings as the Preview equalizer (except the on/off slider)  
* We will also need a way to display the waveform of the song as it plays. However, real estate is scarce now. One thing we could do is do it like MusicBee: replace the track progress sliders with waveforms that show track progress and can be used to control it. However, before we start, make me a few other suggestions.
