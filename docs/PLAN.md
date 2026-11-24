# Plan d'amélioration

Chaque étape produit une version numérotée, s'ouvre sur un plan de caméra centré sur l'amélioration, propose un bouton avant / après, et n'est verrouillée qu'après validation.

1. **Passage à WebGPU** (sans repli WebGL). Particules sur la carte graphique par shaders de calcul ; hauteur du terrain en texture pour les collisions ; socle pour l'herbe, le volumétrique et la pluie.
2. **Matériaux de pierre.** Granit procédural dans Blender (Voronoï multi-échelle, déformation de domaine, rugosité par minéral, usure par la courbure), cuit en textures.
3. **Sol.** Herbe, terre, boue et roche mélangées par masques de pente, de creux et d'usure ; mélange par la hauteur ; variations de teinte à grande échelle.
4. **Éclairage cuit.** Une lightmap par source (lune, braseros, éclairs) recombinée en temps réel ; sondes de lumière pour les objets mobiles ; ombres mixtes.
5. **Vie des lumières.** Vacillement multi-fréquence des braseros, déplacement de la source, teinte liée à l'intensité, synchronisation avec les flammes.
6. **Éclairs réalistes.** Traceur ramifié puis arc en retour ; canal en ruban lumineux avec halo ; ombres nettes ; impact sur colonne en éclatement de surface, sans effondrement.
7. **Atmosphère et pluie.** Brouillard en hauteur, lumière volumétrique ; pluie en trois couches, éclairée à contre-jour, bloquée sous les architraves ; surfaces mouillées et flaques.
8. **Destruction réaliste des rochers.** Rochers pré-fracturés (Voronoï), rupture par la force de contact, continuité du mouvement, budget de 2 à 4 ms de physique.
9. **Impacts et herbe.** Temple indestructible avec masques de dégâts ; herbe instanciée autour de la caméra, trois niveaux de détail, animée par le vent.
