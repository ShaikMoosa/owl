import { useEffect, useRef, useState } from "react";

/** Pixels shown across the loupe; odd, so one of them is in the middle. */
const PIXELS = 11;
const CELL = 12;
const SIZE = PIXELS * CELL;

type Props = {
  image: HTMLImageElement;
  /** The image pixel under the pointer. */
  pixel: { x: number; y: number };
  /** The pointer, in window coordinates. */
  pointer: { x: number; y: number };
};

/** A loupe over the frozen image, with the pixel's position and colour. */
export default function Magnifier({ image, pixel, pointer }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [colour, setColour] = useState<number[] | null>(null);

  useEffect(() => {
    const context = canvas.current?.getContext("2d", { willReadFrequently: true });
    if (!context) return;
    context.clearRect(0, 0, SIZE, SIZE);
    // Whole pixels, not a blend of neighbours.
    context.imageSmoothingEnabled = false;
    const half = (PIXELS - 1) / 2;
    context.drawImage(image, pixel.x - half, pixel.y - half, PIXELS, PIXELS, 0, 0, SIZE, SIZE);
    const [r, g, b] = context.getImageData(SIZE / 2, SIZE / 2, 1, 1).data;
    setColour([r, g, b]);
  }, [image, pixel.x, pixel.y]);

  // Below and to the right of the pointer, unless that would leave the screen.
  const left = pointer.x + 18 + SIZE > window.innerWidth ? pointer.x - 18 - SIZE : pointer.x + 18;
  const top = pointer.y + 18 + SIZE + 48 > window.innerHeight ? pointer.y - 18 - SIZE - 48 : pointer.y + 18;
  const hex = colour ? `#${colour.map((part) => part.toString(16).padStart(2, "0")).join("").toUpperCase()}` : null;

  return (
    <div className="pointer-events-none absolute flex flex-col items-center gap-2" style={{ left, top }}>
      <div className="relative overflow-hidden rounded-full border-[3px] border-white bg-black shadow-xl"
        style={{ width: SIZE, height: SIZE }}>
        <canvas ref={canvas} width={SIZE} height={SIZE} className="absolute -top-[3px] -left-[3px]" />
        <div className="absolute border-2 border-red-500"
          style={{ left: SIZE / 2 - CELL / 2 - 3, top: SIZE / 2 - CELL / 2 - 3, width: CELL, height: CELL }} />
      </div>
      <div className="rounded-[7px] bg-[#202228] px-2.5 py-1 text-[11px] whitespace-nowrap text-white">
        <p className="font-medium">X {pixel.x} Y {pixel.y}</p>
        {hex && colour && (
          <p className="flex items-center gap-1.5 text-[#9a9ea8]">
            <span className="size-2.5 rounded-[2px]" style={{ backgroundColor: hex }} />
            <span>{hex}</span>
            <span>RGB {colour.join(" ")}</span>
          </p>
        )}
      </div>
    </div>
  );
}
