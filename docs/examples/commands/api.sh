mcman api modrinth project sodium                                           # one project
mcman api modrinth versions sodium --loader fabric --game-version 1.21.1    # filtered versions
mcman api modrinth version P6SEPTir                                         # one version
mcman api modrinth version-of-file b3010f80fdc0d2b152bdf8185a614b55a910a455 # by file hash
mcman api curseforge project jei                                            # needs a key
mcman api curseforge files jei --loader neoforge --game-version 1.21.1      # filtered files
mcman api curseforge file jei 5846880                                       # one file
mcman api hangar project ViaVersion                                         # one plugin
mcman api hangar versions ViaVersion --game-version 1.21.1                  # filtered versions
mcman api hangar version ViaVersion 5.0.0                                   # one version
mcman api spigot resource 6245                                              # one plugin
mcman api spigot versions 6245                                              # its newest versions
mcman api spigot version 6245 625258                                        # one version
mcman api github repository EssentialsX/Essentials                          # one repository
mcman api github releases EssentialsX/Essentials                            # all releases
mcman api github release EssentialsX/Essentials                             # latest release
mcman api papermc versions paper                                            # Paper's versions
mcman api papermc builds paper 1.21.1                                       # builds of 1.21.1
mcman api papermc build paper 1.21.1                                        # latest build
mcman api mojang versions                                                   # Minecraft versions
mcman api fabric loaders                                                    # Fabric loaders
mcman api quilt loaders                                                     # Quilt loaders
mcman api forge promotions                                                  # recommended builds
mcman api neoforge versions                                                 # NeoForge versions
mcman api neoforge versions --xml                                           # raw XML
mcman api maven metadata https://repo.maven.apache.org/maven2 org.xerial sqlite-jdbc   # artifact versions
mcman api jenkins build https://ci.lucko.me LuckPerms                       # last build
mcman api buildtools version 1.21.1                                         # BuildTools info
