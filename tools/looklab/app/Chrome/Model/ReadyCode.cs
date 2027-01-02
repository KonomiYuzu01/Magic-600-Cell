using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Threading;

namespace Magic600.Chrome;

/// <summary>.NET compiles a method at its first call, so the first room, the first preview and the first commit of a start waited 7 to 26 ms more than any
/// later one (S5e). The program's own methods are compiled beside the window instead, once it stands. Nothing of them runs by that, and nothing of the engine
/// is touched: a method that is called before its turn is compiled by its call, as before.</summary>
public static class ReadyCode
{
    private static int begun;

    /// <summary>The methods that can be compiled by themselves: with a body of their own, and not open for a type that only a call names.</summary>
    public static IEnumerable<MethodBase> Of(IEnumerable<Type> types)
    {
        const BindingFlags all = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;
        foreach (Type type in types.Where(type => !type.ContainsGenericParameters && !type.IsInterface))
            foreach (MethodBase one in type.GetMethods(all).Cast<MethodBase>().Concat(type.GetConstructors(all & ~BindingFlags.Static)))
                if (!one.IsAbstract && !one.ContainsGenericParameters && (one.Attributes & MethodAttributes.PinvokeImpl) == 0 && (one.GetMethodImplementationFlags() & (MethodImplAttributes.InternalCall | MethodImplAttributes.Runtime)) == 0) yield return one;
    }

    /// <summary>How many were compiled. One that cannot be is left to its call, which then says why.</summary>
    public static int Prepare(IEnumerable<MethodBase> methods, CancellationToken ends = default)
    {
        int done = 0;
        foreach (MethodBase one in methods)
        {
            if (ends.IsCancellationRequested) break;
            try { RuntimeHelpers.PrepareMethod(one.MethodHandle); done++; } catch (Exception) { }
        }
        return done;
    }

    /// <summary>Begins once for the program, on a thread of its own. It gives way to none: the window may wait for the one method that is compiled right
    /// now, and on a busy machine a thread that gives way would hold it for long.</summary>
    public static void Begin(Assembly program, Action<int, TimeSpan>? told = null)
    {
        if (Interlocked.Exchange(ref begun, 1) != 0) return;
        new Thread(() =>
        {
            var took = System.Diagnostics.Stopwatch.StartNew(); Type[] types;
            try { types = program.GetTypes(); } catch (ReflectionTypeLoadException some) { types = some.Types.OfType<Type>().ToArray(); }
            int done = Prepare(Of(types)); told?.Invoke(done, took.Elapsed);
        }) { IsBackground = true, Name = "ReadyCode" }.Start();
    }
}
