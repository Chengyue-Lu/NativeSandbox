import java.lang.reflect.Constructor;
import java.util.Collections;
import java.util.Locale;

public final class GeometryProbe {
    private static final Class<?>[] BOX_COORDINATES = {
        double.class, double.class, double.class, double.class, double.class, double.class
    };

    public static void main(String[] arguments) throws Exception {
        boolean modern = arguments[0].equals("26.3");
        Class<?> positionType = Class.forName(modern ? "net.minecraft.core.BlockPos" : "et");
        Class<?> boxType = Class.forName(modern ? "net.minecraft.world.phys.AABB" : "bhb");
        Class<?> vectorType = Class.forName(modern ? "net.minecraft.world.phys.Vec3" : "bhe");
        Object position = modern
            ? positionType.getMethod("containing", double.class, double.class, double.class)
                .invoke(null, -0.01, 15.99, 16.0)
            : positionType.getConstructor(double.class, double.class, double.class)
                .newInstance(-0.01, 15.99, 16.0);
        Object x = positionType.getMethod(modern ? "getX" : "p").invoke(position);
        Object y = positionType.getMethod(modern ? "getY" : "q").invoke(position);
        Object z = positionType.getMethod(modern ? "getZ" : "r").invoke(position);

        Constructor<?> cuboid = boxType.getConstructor(BOX_COORDINATES);
        Object wall = cuboid.newInstance(5.0, 1.0, 3.0, 6.0, 2.0, 4.0);
        Object player = cuboid.newInstance(3.42, 1.0, 3.22, 3.98, 2.72, 3.78);
        double movement;
        if (modern) {
            Class<?> shapes = Class.forName("net.minecraft.world.phys.shapes.Shapes");
            Class<?> axisType = Class.forName("net.minecraft.core.Direction$Axis");
            Object shape = shapes.getMethod("create", boxType).invoke(null, wall);
            movement = (Double) shapes.getMethod("collide", axisType, boxType, Iterable.class, double.class)
                .invoke(null, axisType.getField("X").get(null), player, Collections.singletonList(shape), 2.0);
        } else {
            movement = (Double) boxType.getMethod("a", boxType, double.class).invoke(wall, player, 2.0);
        }
        String intersection = modern ? "intersects" : "a";
        boolean touching = (Boolean) boxType.getMethod(intersection, BOX_COORDINATES)
            .invoke(wall, 4.44, 1.0, 3.22, 5.0, 2.72, 3.78);
        boolean overlapping = (Boolean) boxType.getMethod(intersection, BOX_COORDINATES)
            .invoke(wall, 4.45, 1.0, 3.22, 5.01, 2.72, 3.78);

        Constructor<?> vector = vectorType.getConstructor(double.class, double.class, double.class);
        Object start = vector.newInstance(-3.5, 2.54, 9.0);
        Object end = vector.newInstance(-3.5, 2.54, 3.0);
        Object target = cuboid.newInstance(-4.0, 2.0, 4.0, -3.0, 3.0, 5.0);
        Object face;
        if (modern) {
            Object zero = positionType.getConstructor(int.class, int.class, int.class).newInstance(0, 0, 0);
            Object hit = boxType.getMethod("clip", Iterable.class, vectorType, vectorType, positionType)
                .invoke(null, Collections.singletonList(target), start, end, zero);
            face = hit.getClass().getMethod("getDirection").invoke(hit);
        } else {
            Object hit = boxType.getMethod("b", vectorType, vectorType).invoke(target, start, end);
            face = hit.getClass().getField("b").get(hit);
        }
        System.out.printf(Locale.ROOT,
            "{\"block_position\":[%s,%s,%s],\"collision\":{\"stopped_center_x\":%s,"
            + "\"touching_intersects\":%b,\"overlapping_intersects\":%b},\"ray_face\":\"%s\"}%n",
            x, y, z, 3.7 + movement, touching, overlapping, ((Enum<?>) face).name());
    }
}
