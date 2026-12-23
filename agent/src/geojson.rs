//! GeoJSON armado desde los resultados de las tools, nunca desde el texto del modelo.

use std::collections::HashSet;

use serde_json::{json, Value};

/// FeatureCollection con las paradas y los spots de estos resultados, sin repetidos.
pub fn coleccion(resultados: &[Value]) -> Value {
    let mut features = Vec::new();
    for resultado in resultados {
        juntar(resultado, &mut features);
    }
    let mut vistos = HashSet::new();
    features.retain(|f: &Value| vistos.insert(f.to_string()));
    json!({"type": "FeatureCollection", "features": features})
}

fn juntar(valor: &Value, features: &mut Vec<Value>) {
    match valor {
        Value::Array(lista) => lista.iter().for_each(|v| juntar(v, features)),
        Value::Object(campos) if campos.contains_key("itinerario_id") => {
            juntar_paradas(valor, features);
            juntar_cambios(valor, features);
        }
        Value::Object(campos)
            if campos.contains_key("spot_id") && campos.contains_key("atribucion") =>
        {
            features.push(spot(valor));
        }
        Value::Object(campos) => campos.values().for_each(|v| juntar(v, features)),
        _ => {}
    }
}

/// Una feature por parada, si el itinerario trae el detalle de cada día.
fn juntar_paradas(itinerario: &Value, features: &mut Vec<Value>) {
    for dia in lista(&itinerario["dias"]) {
        // replanificar no trae dias en la raíz, sino un resumen sin coordenadas: ahí no hay lista.
        for parada in lista(&dia["paradas"]) {
            let imperdible = lista(&parada["escenas"])
                .iter()
                .any(|e| e["imperdible"] == true);
            let propiedades = json!({
                "tipo": "parada",
                "itinerario_id": itinerario["itinerario_id"],
                "version": itinerario["version"],
                "dia": dia["dia"],
                "fecha": dia["fecha"],
                "parada": parada["parada"],
                "nombre": parada["nombre"],
                "imperdible": imperdible,
                "excursion": dia["excursion"] == true,
                "km_desde_dia_anterior": dia["km_desde_dia_anterior"],
                "clima": dia["clima"],
                "etiqueta": dia["etiqueta"],
                "minutos_desde_anterior": parada["minutos_desde_anterior"],
                "escenas": parada["escenas"],
            });
            features.push(feature(parada, propiedades));
        }
    }
}

/// Los spots del diff de replanificar, marcados según entren o salgan del itinerario.
fn juntar_cambios(itinerario: &Value, features: &mut Vec<Value>) {
    for (campo, cambio) in [("entran", "entra"), ("salen", "sale")] {
        for lugar in lista(&itinerario["diff"][campo]) {
            let mut feature = spot(lugar);
            let propiedades = &mut feature["properties"];
            propiedades["itinerario_id"] = itinerario["itinerario_id"].clone();
            propiedades["version"] = itinerario["version"].clone();
            propiedades["cambio"] = cambio.into();
            features.push(feature);
        }
    }
}

/// Todos los campos del spot van a las propiedades, menos las coordenadas.
fn spot(lugar: &Value) -> Value {
    let mut propiedades = lugar.clone();
    if let Some(campos) = propiedades.as_object_mut() {
        campos.remove("latitud");
        campos.remove("longitud");
        campos.insert("tipo".into(), "spot".into());
    }
    feature(lugar, propiedades)
}

/// Sin coordenadas, la geometría es null, como indica el estándar.
fn feature(lugar: &Value, propiedades: Value) -> Value {
    let geometria = lugar["longitud"]
        .as_f64()
        .zip(lugar["latitud"].as_f64())
        .map(|(lon, lat)| json!({"type": "Point", "coordinates": [lon, lat]}));
    json!({"type": "Feature", "geometry": geometria, "properties": propiedades})
}

fn lista(valor: &Value) -> &[Value] {
    valor.as_array().map_or(&[], Vec::as_slice)
}
