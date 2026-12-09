import java.io.PrintStream;
import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;

public final class HopperProbe {
    private final boolean modern;
    private final Class<?> inventory;
    private final Constructor<?> stack;
    private final Method count;
    private final Method insert;
    private final Object iron;

    private HopperProbe(boolean modern) throws Exception {
        this.modern = modern;
        if (modern) {
            Class.forName("net.minecraft.SharedConstants").getMethod("tryDetectVersion").invoke(null);
            Class.forName("net.minecraft.server.Bootstrap").getMethod("bootStrap").invoke(null);
            Class<?> stackType = Class.forName("net.minecraft.world.item.ItemStack");
            inventory = Class.forName("net.minecraft.world.Container");
            stack = stackType.getConstructor(Class.forName("net.minecraft.world.level.ItemLike"), int.class);
            count = stackType.getMethod("getCount");
            iron = Class.forName("net.minecraft.world.item.Items").getField("IRON_INGOT").get(null);
            // A detached inventory needs the item capacity normally bound during data loading.
            Class<?> componentMap = Class.forName("net.minecraft.core.component.DataComponentMap");
            Class<?> componentType = Class.forName("net.minecraft.core.component.DataComponentType");
            Object maximum = Class.forName("net.minecraft.core.component.DataComponents")
                .getField("MAX_STACK_SIZE").get(null);
            Object builder = componentMap.getMethod("builder").invoke(null);
            builder.getClass().getMethod("set", componentType, Object.class).invoke(builder, maximum, 64);
            Object components = builder.getClass().getMethod("build").invoke(builder);
            Object holder = iron.getClass().getMethod("builtInRegistryHolder").invoke(iron);
            holder.getClass().getMethod("bindComponents", componentMap).invoke(holder, components);
            insert = Class.forName("net.minecraft.world.level.block.entity.HopperBlockEntity")
                .getMethod("addItem", inventory, inventory, stackType,
                           Class.forName("net.minecraft.core.Direction"));
        } else {
            Class.forName("ni").getMethod("c").invoke(null);
            Class<?> item = Class.forName("ain");
            Class<?> stackType = Class.forName("aip");
            inventory = Class.forName("tv");
            stack = stackType.getConstructor(item, int.class);
            count = stackType.getMethod("E");
            iron = item.getMethod("b", String.class).invoke(null, "minecraft:iron_ingot");
            insert = Class.forName("avw").getMethod("a", inventory, inventory, stackType,
                                                    Class.forName("fa"));
        }
        if (count(stack.newInstance(iron, 7)) != 7) {
            throw new IllegalStateException("Unexpected pinned item count accessor");
        }
    }

    private int count(Object itemStack) throws Exception {
        return (Integer) count.invoke(itemStack);
    }

    private String run(int... initial) throws Exception {
        Object[] slots = new Object[initial.length];
        int before = 0;
        for (int i = 0; i < slots.length; i++) {
            slots[i] = stack.newInstance(iron, initial[i]);
            before += initial[i];
        }
        int[] reads = {0};
        Object container = Proxy.newProxyInstance(inventory.getClassLoader(), new Class<?>[] { inventory },
            (object, method, args) -> {
                String name = method.getName();
                if (name.equals(modern ? "getContainerSize" : "w_")) return slots.length;
                if (name.equals(modern ? "getItem" : "a") && method.getParameterCount() == 1
                        && method.getParameterTypes()[0] == int.class) {
                    reads[0]++;
                    return slots[(Integer) args[0]];
                }
                if (name.equals(modern ? "setItem" : "a") && method.getParameterCount() == 2
                        && method.getParameterTypes()[0] == int.class) {
                    slots[(Integer) args[0]] = args[1];
                    return null;
                }
                if (name.equals(modern ? "isEmpty" : "x_")) {
                    for (Object value : slots) {
                        if (count(value) > 0) return false;
                    }
                    return true;
                }
                if (name.equals(modern ? "canPlaceItem" : "b")) return true;
                if (name.equals(modern ? "getMaxStackSize" : "h")) return 64;
                if (name.equals(modern ? "setChanged" : "y_")) return null;
                throw new IllegalStateException("Unexpected inventory access: " + method);
            });
        Object leftover = insert.invoke(null, null, container, stack.newInstance(iron, 1), null);
        int after = 0;
        for (Object item : slots) after += count(item);
        if (after + count(leftover) != before + 1) {
            throw new IllegalStateException("Insertion violated item conservation");
        }
        return "{\"moved\":" + (after - before) + ",\"remaining\":" + count(leftover)
            + ",\"slot_reads\":" + reads[0] + "}";
    }

    public static void main(String[] arguments) throws Exception {
        PrintStream report = System.out;
        HopperProbe probe = new HopperProbe("26.3".equals(arguments[0]));
        report.println("{\"empty\":" + probe.run(0, 0, 0, 0, 0)
            + ",\"one_open\":" + probe.run(64, 64, 64, 64, 63)
            + ",\"full\":" + probe.run(64, 64, 64, 64, 64) + "}");
    }
}
