export interface Wire {
	from: number;
	kind: string;
	to: string[];
}

export interface WirePath {
	key: string;
	kind: string;
	d: string;
}

interface Point {
	x: number;
	y: number;
}

interface Measured {
	wire: Wire;
	start: Point;
	ends: (Point & { row: string })[];
}

const CORNER = 6;
const WIDEST_LANE = 12;
const TOO_CLOSE = 6;
const OVERLAP_COST = 100;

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

function horizontalSegments({ start, ends }: Measured, lane: number) {
	const span = (from: number, to: number, y: number) => ({ left: Math.min(from, to), right: Math.max(from, to), y });
	return [span(start.x, lane, start.y), ...ends.map((end) => span(lane, end.x, end.y))];
}

function crossingCost(items: Measured[], lanes: number[]): number {
	let cost = 0;

	items.forEach((item, i) => {
		const own = horizontalSegments(item, lanes[i]);

		items.forEach((other, j) => {
			if (i === j) return;
			const heights = [other.start.y, ...other.ends.map((end) => end.y)];
			const top = Math.min(...heights);
			const bottom = Math.max(...heights);

			for (const flat of own) {
				if (lanes[j] > flat.left && lanes[j] < flat.right && flat.y > top && flat.y < bottom) cost += 1;

				for (const facing of horizontalSegments(other, lanes[j])) {
					const beside = Math.min(flat.right, facing.right) - Math.max(flat.left, facing.left);
					if (beside > 0 && Math.abs(flat.y - facing.y) < TOO_CLOSE) cost += OVERLAP_COST;
				}
			}
		});
	});

	return cost;
}

function untangleLanes(items: Measured[], positions: number[]): number[] {
	const lanes = [...positions];
	let best = crossingCost(items, lanes);
	let improved = true;

	while (improved) {
		improved = false;

		for (let i = 0; i < lanes.length; i++) {
			for (let j = i + 1; j < lanes.length; j++) {
				[lanes[i], lanes[j]] = [lanes[j], lanes[i]];
				const cost = crossingCost(items, lanes);

				if (cost < best) {
					best = cost;
					improved = true;
				} else {
					[lanes[i], lanes[j]] = [lanes[j], lanes[i]];
				}
			}
		}
	}

	return lanes;
}

export function routeWires(stage: HTMLElement, wires: Wire[]): WirePath[] {
	const origin = stage.getBoundingClientRect();
	const [source, outputs] = [".source", ".outputs"].map((part) => stage.querySelector(part)!.getBoundingClientRect());
	const stacked = outputs.top >= source.bottom;
	const middle = (box: DOMRect) => box.top + box.height / 2 - origin.top;

	const measured: Measured[] = wires.map((wire) => {
		const line = stage.querySelector(`[data-line="${wire.from}"]`)!;
		const anchor = line.querySelector(stacked ? ".mark" : ".text")!.getClientRects()[0];
		const start = { x: (stacked ? anchor.left - 1 : anchor.right + 6) - origin.left, y: middle(anchor) };
		const ends = wire.to.map((row) => {
			const mark = stage.querySelector(`[data-row="${CSS.escape(row)}"] .mark`)!.getBoundingClientRect();
			return { row, x: mark.left - 2 - origin.left, y: middle(mark) };
		});

		return { wire, start, ends };
	});

	const [near, far] = stacked
		? [source.left - origin.left - 8, 2]
		: [source.right - origin.left + 12, outputs.left - origin.left - 16];
	const spacing = Math.sign(far - near) * Math.min(WIDEST_LANE, Math.abs(far - near) / Math.max(1, wires.length - 1));
	const first = stacked ? near : (near + far - spacing * (wires.length - 1)) / 2;
	const lanes = untangleLanes(
		measured,
		measured.map((_, index) => first + spacing * index),
	);

	return measured.flatMap(({ wire, start, ends }, index) =>
		ends.map((end) => ({
			key: `${wire.from}>${end.row}`,
			kind: wire.kind,
			d: elbow(start, lanes[index], end),
		})),
	);
}
