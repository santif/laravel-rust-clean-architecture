# Cover image prompt

Prompt for generating the cover of the [Medium article](https://medium.com/@santif/laravel-rust-clean-architecture-and-functional-domain-driven-design-d72d419b5014). The style follows the diagrams in this folder, which use flat shapes and the same palette.

## Prompt

```text
Flat vector editorial illustration for a software architecture article, wide 16:9 format.

Three nested rounded panels seen from the front, drawn as clean layers of cut paper with thin, soft shadows. The outer panel is pale blue (#B7CCFF) and is divided by a thin vertical line into a left half and a right half of equal size and importance. The middle panel is warm yellow (#F8D970). The inner panel is mint green (#9EE1C3) and is the visual center of the image.

Two short arrows in strong blue (#2246B8) point inward: one goes from the left half of the outer panel to the middle panel, the other goes from the right half of the outer panel to the middle panel. A third arrow goes from the middle panel to the inner panel. No arrow points outward.

On the inner panel, a white expense claim card with a perforated left edge shows a few plain horizontal bars in navy (#132656) in place of text and a small round check mark. In the left half of the outer panel, a simple browser window outline. In the right half, a simple database cylinder outline.

Background: a single light gray-blue (#E6ECF5). Generous empty margins, balanced and symmetrical composition, even lighting, crisp edges, limited palette. The image must remain readable as a small thumbnail.

No words, letters, numbers or logos anywhere in the image.
```

## Exclusions

For generators that accept a negative prompt:

```text
text, letters, numbers, logos, watermark, glass, glossy surfaces, neon glow, lens flare, 3D render, photorealism, people, hands, gears, circuit boards, crabs, busy background
```

## Format

- Aspect ratio 16:9, at least 1400 × 788 pixels. 2400 × 1350 is preferable.
- PNG, without transparency.
- The title stays out of the image because Medium shows it above the cover.

## Review

- The two halves of the outer panel sit side by side. They stand for presentation and infrastructure, which share the `app` crate.
- Every arrow points toward the inner panel, which stands for the domain. The middle panel stands for the application.

## Alternative text

> Three nested panels. The outer one holds a browser window and a database, and arrows point from both toward the middle panel and then to an expense claim in the center.
