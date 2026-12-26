<script setup>
import OutputPicture from "../.vitepress/how-it-works/OutputPicture.vue";
</script>

# Groups

Lets say you have two servers with different modpacks, but they share some common mods. The `target` node only includes addons and packages that are defined in the same and parent scopes. So if you want to share some common mods between two servers, you can use a `group` node:

```kdl
dir "mods" {
	use modrinth create
}

group red {
	dir "mods" {
		use modrinth farmers-delight
	}

	target "red-server" path="./output/red-server" type="server"
}

group blue {
	dir "mods" {
		use modrinth create-aeronautics
	}

	target "blue-server" path="./output/blue-server" type="server"
}
```

This manifest defines two groups, `red` and `blue`. Each group has its own target, but they both share the `mods` folder defined in the parent scope. This means that both servers will have the Create mod, but the red server will also have Farmer's Delight, while the blue server will have Create Aeronautics.

<OutputPicture picture="groups" />

## A server and a pack

<!-- the server jar goes in the server's group -->
