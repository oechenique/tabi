# ADR 0001 · DuckDB en vez de Databricks/Snowflake

**Estado:** aceptada

## Contexto
Tabi es una POC de portfolio con presupuesto mínimo. Se quiere mostrar un lakehouse con patrón Medallion sin pagar un warehouse en la nube.

## Decisión
Usar DuckDB como motor, con extensiones spatial y h3.

## Consecuencias
- Costo cero y corre en una notebook.
- Se mantiene el mismo patrón Medallion que en Databricks/Snowflake.
- Un solo archivo de base, sin concurrencia multiusuario: suficiente para la POC.
