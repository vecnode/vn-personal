---
title: Corpus de tensão
subtitle: Um documento que força cada caminho do motor
author: L. Arandas
date: 2026-12-08
---

# Introdução

Este documento existe para ser convertido, não para ser lido. Ele força o motor de
paginação em cada ponto onde uma decisão pode estar errada: um título que não cabe numa
linha, uma tabela que atravessa páginas, listas dentro de listas dentro de listas, um bloco
de código mais largo do que a coluna, uma imagem, notas de pé e um endereço sem ponto de
quebra.

## Um título suficientemente longo para ter de quebrar em duas linhas e ainda assim continuar a ser um título de secção

O parágrafo que segue um título assim testa a regra de manter o título com as primeiras
linhas do que vem depois. Ele precisa de ter palavras suficientes para ocupar mais de duas
linhas na coluna, porque uma linha só não prova nada: **forte**, *ênfase*, ~~riscado~~,
`código embutido` e uma ligação para [o sítio do projeto](https://example.com/um/caminho).

Uma ligação absoluta muito longa sem qualquer ponto de quebra:
<https://example.com/um/caminho/tão/comprido/que/não/tem/um/espaço/onde/quebrar/0000000000>.

E um endereço de correio escrito à mão, [l.pintoarandas@arts.ac.uk](l.pintoarandas@arts.ac.uk),
que um leitor espera poder clicar.

## Listas

1. Primeiro item, com uma explicação que ocupa uma linha inteira e talvez mais do que isso.
2. Segundo item.
   - Um subitem.
   - Outro subitem, com `código`.
     - Um sub-subitem.
       - Um sub-sub-subitem, que já é fundo suficiente para qualquer leitor.
3. Terceiro item.

- [x] Uma tarefa feita.
- [ ] Uma tarefa por fazer.
- [ ] Outra, com **forte** e um [link](https://example.com/).

> Uma citação que também tem um parágrafo inteiro de texto, porque uma citação de uma linha
> não testa o recuo, a barra vertical nem a cor.
>
> > E uma citação dentro de uma citação, que testa o segundo nível.

## A tabela que atravessa páginas

| Coluna | Outra coluna | Uma terceira coluna com um nome mais longo | Número |
|---|---|---|---|
| 1 | Texto curto | Um valor que ocupa espaço e obriga a coluna a ser larga | 1 |
| 2 | Texto curto | Outro valor | 2 |
| 3 | Texto curto | Outro valor | 3 |
| 4 | Texto curto | Outro valor | 4 |
| 5 | Texto curto | Outro valor | 5 |
| 6 | Texto curto | Outro valor | 6 |
| 7 | Texto curto | Outro valor | 7 |
| 8 | Texto curto | Outro valor | 8 |
| 9 | Texto curto | Outro valor | 9 |
| 10 | Texto curto | Outro valor | 10 |
| 11 | Texto curto | Outro valor | 11 |
| 12 | Texto curto | Outro valor | 12 |
| 13 | Texto curto | Outro valor | 13 |
| 14 | Texto curto | Outro valor | 14 |
| 15 | Texto curto | Outro valor | 15 |
| 16 | Texto curto | Outro valor | 16 |
| 17 | Texto curto | Outro valor | 17 |
| 18 | Texto curto | Outro valor | 18 |
| 19 | Texto curto | Outro valor | 19 |
| 20 | Texto curto | Outro valor | 20 |
| 21 | Texto curto | Outro valor | 21 |
| 22 | Texto curto | Outro valor | 22 |
| 23 | Texto curto | Outro valor | 23 |
| 24 | Texto curto | Outro valor | 24 |
| 25 | Texto curto | Outro valor | 25 |
| 26 | Texto curto | Outro valor | 26 |
| 27 | Texto curto | Outro valor | 27 |
| 28 | Texto curto | Outro valor | 28 |
| 29 | Texto curto | Outro valor | 29 |
| 30 | Texto curto | Outro valor | 30 |

## Código

Um bloco cujo conteúdo é mais largo do que a coluna de texto, para provar que ele transborda
de forma visível em vez de desaparecer:

```rust
fn o_nome_desta_funcao_e_longo_o_suficiente_para_nao_caber_na_coluna_de_texto(argumento_um: usize, argumento_dois: usize) -> usize { argumento_um + argumento_dois }
```

```
uma linha de código que também não cabe na coluna de texto, sem linguagem declarada, para o caso de o realce não existir
```

## A imagem

![Uma imagem de prova, para medir o espaço que ocupa.](figure.png)

Texto depois da imagem, para provar que a legenda não come o parágrafo seguinte.

## Notas

Uma frase com uma nota de pé.[^um] E outra nota, mais abaixo.[^dois]

[^um]: A primeira nota, com uma frase inteira.

[^dois]: A segunda nota, que tem duas frases. E um [link](https://example.com/nota).

### Uma subsecção

Texto dentro de uma subsecção, para o índice ter dois níveis.

#### E uma sub-subsecção

Texto dentro da sub-subsecção.

## Conclusão

A última secção, para que o índice tenha uma entrada no fim e o número de páginas seja
estável entre duas conversões do mesmo ficheiro.
