# Give players updates with packweave

<<< @/examples/target/packweave.kdl{kdl}

`mcman build`, put the `pack` folder on a web server and point `packweaver.jar` at it (mcman doesn't include it).

Every update replaces players' files, `options.txt` too. Client-only and server-only configs need a packweave updater newer than 2.0.1.
