"""Desenha assets/icon.ico: um "i" itálico que é um carro visto de cima, com uma luz de troca no pingo.

    py tools/icon.py          (precisa do Pillow)
"""
import sys
from PIL import Image, ImageDraw

INK, WHITE = "#17181A", "#F5F6F6"
N = 1920  # divisível por todos os tamanhos pequenos: cada pixel sai de um quadrado inteiro


def draw(size):
    """Coordenadas em 0..256. Até 24 px o desenho cresce e perde os detalhes que virariam borrão."""
    small = size <= 24
    k = N / 256
    px = lambda *v: [a * k for a in v]
    x, y, w, h, dot, r = (82, 104, 92, 146, 41, 38) if small else (87, 108, 82, 132, 50, 35)
    mark = Image.new("RGBA", (N, N))
    d = ImageDraw.Draw(mark)
    at = lambda *pts: [((x + w * a) * k, (y + h * b) * k) for a, b in pts]
    d.rounded_rectangle(px(x, y, x + w, y + h), w * 0.27 * k, WHITE)
    if small:
        d.polygon(at((0.18, 0.26), (0.82, 0.26), (0.82, 0.43), (0.18, 0.43)), INK)
    else:  # para-brisa curvo e vidro de trás
        arc = [(0.15 + 0.7 * t, 0.27 - 0.13 * 2 * t * (1 - t)) for t in [i / 24 for i in range(25)]]
        d.polygon(at(*arc, (0.75, 0.43), (0.25, 0.43)), INK)
        d.polygon(at((0.26, 0.77), (0.74, 0.77), (0.84, 0.87), (0.16, 0.87)), INK)
    d.ellipse(px(128 - r, dot - r, 128 + r, dot + r), WHITE)
    mark = mark.rotate(-14, Image.BICUBIC)
    # O fundo escuro fica em todos: sem ele o branco sumiria na barra clara do Windows.
    tile = Image.new("RGBA", (N, N))
    ImageDraw.Draw(tile).rounded_rectangle((0, 0, N - 1, N - 1), 56 * k, INK)
    return Image.alpha_composite(tile, mark).resize((size, size), Image.BOX)


if __name__ == "__main__":
    big, *rest = [draw(s) for s in (256, 64, 48, 40, 32, 24, 20, 16)]
    out = sys.argv[1] if len(sys.argv) > 1 else "assets/icon.ico"
    big.save(out, sizes=[i.size for i in (big, *rest)], append_images=rest)
