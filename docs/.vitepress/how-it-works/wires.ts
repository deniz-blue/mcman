import type { Mark } from "./pictures";

export interface Wire {
	row: number;
	mark: Mark;
	to: number[];
}

export interface WirePath {
	key: string;
	mark: Mark;
	d: string;
}

const CORNER = 6;

interface Point {
	x: number;
	y: number;
}

function elbow(start: Point, lane: number, end: Point): string {
	const radius = Math.min(CORNER, Math.abs(end.y - start.y) / 2, Math.abs(lane - start.x), Math.abs(end.x - lane));
	const down = Math.sign(end.y - start.y);
	const first = Math.sign(lane - start.x);
	const second = Math.sign(end.x - lane);

	return (
		`M${start.x} ${start.y}H${lane - first * radius}Q${lane} ${start.y} ${lane} ${start.y + down * radius}` +
		`V${end.y - down * radius}Q${lane} ${end.y} ${lane + second * radius} ${end.y}H${end.x}`
	);
}

export function routeWires(picture: HTMLElement, wires: Wire[], entersFrom: "left" | "right"): WirePath[] {
	const origin = picture.getBoundingClientRect();
	const find = (selector: string) => picture.querySelector(selector)!.getBoundingClientRect();
	const middle = (box: DOMRect) => box.top + box.height / 2 - origin.top;
	const entries = find(".entries-column");
	const beyondEntries = find(".outer-column");

	return wires.flatMap((wire) => {
		const addon = find(`[data-addon="${wire.row}"]`);
		const start = { x: addon.right - origin.left, y: middle(addon) };
		const lane =
			entersFrom === "right"
				? beyondEntries.left + beyondEntries.width / 2 - origin.left
				: (addon.right + entries.left) / 2 - origin.left;

		return wire.to.map((row) => {
			const near = find(`[data-entry="${row}"] ${entersFrom === "right" ? ".name" : ".mark"}`);
			const x = entersFrom === "right" ? near.right + 6 : near.left - 2;
			const end = { x: x - origin.left, y: middle(near) };

			return { key: `${wire.row}>${row}`, mark: wire.mark, d: elbow(start, lane, end) };
		});
	});
}
