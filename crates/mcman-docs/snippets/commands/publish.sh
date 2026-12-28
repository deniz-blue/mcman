mcman publish server ssh://deniz@my-server/srv/mc             # build the target and upload it
mcman publish server ssh://deniz@my-server/~/minecraft        # a folder in your home there
mcman publish server ssh://my-server/srv/mc --dry-run         # only show what would change
mcman publish server ssh://deniz@my-server:2222/srv/mc --yes  # without asking
