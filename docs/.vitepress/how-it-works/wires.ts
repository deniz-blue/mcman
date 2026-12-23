export interface Wire {
	row: number;
	color: string;
	to: number[];
	entersFrom: "left" | "right";
}

export interface WirePath {
	key: string;
	color: string;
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

function firstLineEnd(text: Element): Point {
	const range = document.createRange();
	range.selectNodeContents(text);
	const boxes = [...range.getClientRects()];
	const firstLine = boxes.filter((box) => box.top < boxes[0].bottom);

	return {
		x: Math.max(...firstLine.map((box) => box.right)),
		y: text.getBoundingClientRect().top + parseFloat(getComputedStyle(text).lineHeight) / 2,
	};
}

export function routeWires(picture: HTMLElement, wires: Wire[]): WirePath[] {
	const origin = picture.getBoundingClientRect();
	const find = (selector: string) => picture.querySelector(selector)!.getBoundingClientRect();
	const middle = (box: DOMRect) => box.top + box.height / 2 - origin.top;
	const config = find(".card");
	const files = find(".files-column");
	const beyondFiles = find(".outer-column");

	return wires.flatMap((wire) => {
		const textEnd = firstLineEnd(picture.querySelector(`[data-line="${wire.row}"] .text`)!);
		const start = { x: textEnd.x + 6 - origin.left, y: textEnd.y - origin.top };
		const lane =
			wire.entersFrom === "right"
				? beyondFiles.left + beyondFiles.width / 2 - origin.left
				: (config.right + files.left) / 2 - origin.left;

		return wire.to.map((row) => {
			const file = `[data-file="${row}"]`;
			const near = find(
				wire.entersFrom === "right" ? `${file} .name` : `${file} .mark:has(svg), ${file} .icon`,
			);
			const x = wire.entersFrom === "right" ? near.right + 6 : near.left - 4;
			const end = { x: x - origin.left, y: middle(near) };

			return { key: `${wire.row}>${row}`, color: wire.color, d: elbow(start, lane, end) };
		});
	});
}
