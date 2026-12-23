-- Exports one presentation to PDF with Microsoft PowerPoint.
-- Adapted from powerpoint_export.applescript of PPTX Precise for Mac 1.2.0,
-- Copyright (c) 2026 Wenbiao Zhao, MIT (licenses/pptx-precise-mac/LICENSE).
--
-- Arguments: the snapshot to open, the PDF to write, the user's own file, seconds to wait, and
-- the document's format: "ppt", which may hold macros, or "pptx", which doesn't by now.
-- Only the snapshot is opened and closed: PowerPoint is never quit, and no other presentation is
-- touched. Errors 9001 to 9003 are ours: microsoft.rs says what each means.

on posixPath(thePath)
	set pathText to thePath as text
	if pathText starts with "/" then return pathText
	return POSIX path of pathText
end posixPath

on run argv
	set snapshotPath to item 1 of argv
	set outputPath to item 2 of argv
	set originalPath to item 3 of argv
	set waitSeconds to (item 4 of argv) as integer
	set oldFormat to (item 5 of argv) is "ppt"
	set snapshotFile to POSIX file snapshotPath as alias
	set outputFile to POSIX file outputPath as text
	set opened to missing value
	with timeout of waitSeconds seconds
		tell application id "com.microsoft.Powerpoint"
			repeat with i from 1 to (count of presentations)
				set itsPath to ""
				try
					set itsPath to my posixPath(full name of presentation i)
				end try
				if itsPath is originalPath and saved of presentation i is false then error "unsaved changes" number 9001
			end repeat
			-- Macros never run: newer files come without them (package.rs), and older ones are opened
			-- with macros off. The setting can't be read, so it goes back to the user's own choice.
			if oldFormat then set automation security to msoAutomationSecurityForceDisable
			try
				open snapshotFile
			on error errorText number errorNumber
				if oldFormat then set automation security to msoAutomationSecurityByUI
				error errorText number errorNumber
			end try
			if oldFormat then set automation security to msoAutomationSecurityByUI
			try
				repeat with i from 1 to (count of presentations)
					set itsPath to ""
					try
						set itsPath to my posixPath(full name of presentation i)
					end try
					if itsPath is snapshotPath then
						set opened to presentation i
						exit repeat
					end if
				end repeat
				if opened is missing value then error "the snapshot did not open" number 9002
				try
					save opened in outputFile as save as PDF
				on error errorText number errorNumber
					-- No answer, PowerPoint gone, or cancelled there: those say what they are. Otherwise it
					-- may not write into the folder, which only the user can allow.
					if errorNumber is in {-1712, -609, -600, -128} then error errorText number errorNumber
					error errorText & " (" & errorNumber & ")" number 9003
				end try
				close opened saving no
			on error errorText number errorNumber
				if opened is not missing value then
					try
						close opened saving no
					end try
				end if
				error errorText number errorNumber
			end try
		end tell
	end timeout
end run
