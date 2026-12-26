# Guía TFT

App de escritorio en Rust para elegir compo rápido en TFT (set 19). Marcas tus componentes, objetos,
campeones y aumentos, y las compos se reordenan al instante.

## Uso

- **Componentes y objetos:** clic suma uno, clic derecho lo quita.
- **Campeones y aumentos:** clic marca o desmarca.
- **Artefactos:** marca el que te salió. Verás qué hace, a quién dárselo, y las compos que lo aprovechan suben.
- **Costo 7:** cada compo dice con qué campeón de costo 7 suele terminar, en qué nivel y a quién reemplaza. **Copiar final** copia esa versión.
- **Copiar:** copia el código de la compo. En TFT, abre el Planificador de equipos y pégalo.
- **Rasgos:** cada compo muestra sus rasgos activos, con el color de su nivel. Deja el cursor encima para ver quién los da.
- **Tablero:** muestra dónde va cada campeón, con el frente arriba. **Reflejar** lo pasa al otro lado.
- **Filtros:** Reroll 1/2, Reroll 3, Fast 8 y Fast 9. Se pueden combinar.
- Un clic en un campeón de una compo también lo marca como tuyo.
- **Ctrl+F** busca en todo, en español o en inglés. **Esc** limpia para la siguiente partida.
- Borde verde: ya lo tienes o lo puedes armar. Borde dorado: tienes un componente.

## Cómo ordena

Parte de la posición media de cada compo en el meta y suma puntos (`src/score.rs`) por:

1. Objetos que ya tienes o puedes armar, sin gastar un componente dos veces. Pesan más los del carry principal.
2. Componentes sueltos que sirven para un objeto de la compo.
3. Campeones de la compo que ya tienes.
4. Artefactos, según cuánto mejora con ellos el campeón de la compo que mejor los usa.
5. Emblemas y aumentos que nombran el rasgo principal o un campeón de la compo.

Los aumentos genéricos (oro, experiencia, etc.) no cambian el orden: solo muestran su nivel en OP.GG.
No hay datos públicos que los relacionen con cada compo.

## Estilo de juego

Sale del costo del carry principal: 1 o 2 es Reroll 1/2, 3 es Reroll 3, 4 es Fast 8 y 5 es Fast 9.

## Posicionamiento

Sale de los tableros de jugadores que OP.GG publica en la página de cada compo (`src/boards.rs`). Para cada campeón
se toma la fila más usada y, dentro de ella, la casilla más usada. Las partidas de nivel alto pesan más.
`assets/boards.json` trae una copia del parche 19.2b; con otro parche se consulta la compo al abrir su tablero.
En esa copia, los campeones de `estimated` no tenían tableros en su compo y usan su casilla habitual en las demás.

## Artefactos

Para cada artefacto, `assets/artifacts.json` lista los campeones que mejoran al llevarlo: su puesto medio con él frente
a su puesto medio general, con al menos 1.000 partidas en OP.GG. Con un parche distinto al de esa copia, la app
consulta OP.GG al marcar el artefacto (`src/artifacts.rs`).

## Campeones de costo 7

La lista de compos de OP.GG casi no los trae (solo a Smeech). `assets/late.json` guarda, por compo, el tablero más
jugado que los incluye en su página de OP.GG, con al menos 20 partidas (`src/late.rs`). Es una copia del parche 19.2b.

## Rasgos activos

Se cuentan con los campeones de la compo y los emblemas que da OP.GG (`src/traits.rs`). Los rasgos de cada campeón y
los niveles están en `assets/traits.json` y son fijos por set. K/DA no cuenta campeones sino estrellas, y se estiman
según el estilo de la compo.

## Datos

- Campeones, objetos, aumentos e íconos: Riot Data Dragon.
- Compos y nivel de los aumentos: [OP.GG](https://op.gg/tft/meta-trends/comps).
- Recetas: CommunityDragon (`assets/recipes.json`), extraídas del set 18.
- Códigos del planificador de equipos: `assets/planner_codes.json`. Son fijos por set.
- Tipografía: Inter (licencia OFL, en `assets/fonts`).

Se actualizan al abrir la app y con el botón Actualizar. Sin conexión usa la última copia guardada en
`%LOCALAPPDATA%\guia-tft`, o la que viene dentro del ejecutable. Para cambiar de set, edita `SET` en `src/data.rs` y
reemplaza los archivos de `assets`.

## Compilar

    cargo run --release
    cargo test

Proyecto de fans. No está avalado por Riot Games.
