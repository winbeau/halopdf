-- Closes the snapshot of a stopped conversion, if it is open, and nothing else.
-- Arguments: the snapshot's path. Prints "closed", "not open" or "not running".

on posixPath(thePath)
	set pathText to thePath as text
	if pathText starts with "/" then return pathText
	return POSIX path of pathText
end posixPath

on run argv
	set snapshotPath to item 1 of argv
	if application id "com.microsoft.Powerpoint" is not running then return "not running"
	with timeout of 10 seconds
		tell application id "com.microsoft.Powerpoint"
			repeat with i from 1 to (count of presentations)
				set itsPath to ""
				try
					set itsPath to my posixPath(full name of presentation i)
				end try
				if itsPath is snapshotPath then
					close presentation i saving no
					return "closed"
				end if
			end repeat
		end tell
	end timeout
	return "not open"
end run
